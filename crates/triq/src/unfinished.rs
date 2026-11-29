//! A service that a program was removing or making as it ended, and how triq gets past it.
//!
//! iceoryx2 removes a service when the last program lets go of it, and in steps: it marks the
//! service as going, removes what the service keeps while it runs, and then the file that
//! describes it. A program that ends between two of these leaves a service that no program
//! holds and that none can open or make again: whoever asks for it waits a second and is
//! refused, until the machine is started again. It takes a program that is killed in that
//! instant, or one that ends while a thread of it is still letting go. Left of a service of a
//! runtime's own, no runtime of that name starts. Left of the one on which every runtime says
//! that it changed, no runtime starts at all.
//!
//! iceoryx2 clears such a service away itself whenever it takes a program that died out of
//! one, having looked that no other program is in it. So triq asks it to take this program
//! out, which was never in. A service that some program holds is left as it is; one that none
//! holds is removed, and is then made anew.
//!
//! Not got past so is a service that a program was *making* as it ended. Of that there is only
//! the file that was to describe it, with nothing in it, which iceoryx2 takes for a service
//! that will be finished yet and has no way to remove. [`mend`] removes that file. It is done
//! when triq is asked to, with `triq mend`, and not whenever a service is refused: the file is
//! iceoryx2's, and removing it is nothing iceoryx2 offers.
use crate::raw::{IpcNode, Svc, quiet_logs};
use crate::remote::held;
use crate::{Error, Result};
use iceoryx2::prelude::{CallbackProgression, Config, NodeBuilder, Service, ServiceName, SignalHandlingMode};
use iceoryx2::service::builder::event::{EventOpenError, EventOpenOrCreateError};
use iceoryx2::service::builder::publish_subscribe::{PublishSubscribeOpenError, PublishSubscribeOpenOrCreateError};
use iceoryx2::service::builder::request_response::{RequestResponseOpenError, RequestResponseOpenOrCreateError};
use iceoryx2::service::internal::ServiceInternal;
use iceoryx2::service::messaging_pattern::MessagingPattern;
use iceoryx2::service::service_hash::ServiceHash;
use std::path::PathBuf;

/// What iceoryx2 says when it could neither open a service nor make it.
pub(crate) trait Refused: std::error::Error {
    /// The kind of service that was asked for.
    const KIND: MessagingPattern;

    /// Whether it was refused for a service that was left unfinished: one still marked as
    /// going, or with only its description left, after the second that iceoryx2 gives whoever
    /// is at it to be done.
    fn unfinished(&self) -> bool;
}

macro_rules! refused {
    ($refused:ident, $open:ident, $kind:ident) => {
        impl Refused for $refused {
            const KIND: MessagingPattern = MessagingPattern::$kind;

            fn unfinished(&self) -> bool {
                matches!(self, Self::$open($open::IsMarkedForDestruction | $open::HangsInCreation))
            }
        }
    };
}

refused!(EventOpenOrCreateError, EventOpenError, Event);
refused!(RequestResponseOpenOrCreateError, RequestResponseOpenError, RequestResponse);
refused!(PublishSubscribeOpenOrCreateError, PublishSubscribeOpenError, PublishSubscribe);

/// Open a service or make it, as `open` does, getting past one that was left unfinished.
pub(crate) fn opened<S, E: Refused>(
    ipc: &IpcNode,
    name: &ServiceName,
    open: impl Fn() -> std::result::Result<S, E>,
) -> Result<S> {
    match open() {
        Err(refused) if refused.unfinished() => {}
        opened => return Ok(opened?),
    }
    // This program holds nothing in the service: it was just refused. Taking it out takes
    // nothing out, and has iceoryx2 remove the service if no program is in it.
    let service = ServiceHash::new::<<Svc as Service>::ServiceNameHasher>(name, E::KIND);
    Svc::__internal_remove_node_from_service(ipc.id(), &service, ipc.config())?;
    match open() {
        // Refused again, it is one that this does not clear away.
        Err(refused) if refused.unfinished() => Err(Error::Other(format!(
            "{refused}: the service {name} was left unfinished by a program that ended, and `triq mend` clears it away"
        ))),
        opened => Ok(opened?),
    }
}

/// How a service that no program holds was left.
#[derive(PartialEq)]
enum Left {
    /// By a program that was removing it. iceoryx2 knows the service by this.
    Removing(ServiceHash),
    /// By a program that was making it: there is only this file, which was to describe it.
    Making(PathBuf),
}

/// Every service on the machine that no program holds: what it is called, and how it was left.
/// One that was still being made has no name yet, and is called by its file.
fn left(config: &Config) -> Result<Vec<(String, Left)>> {
    let mut left = Vec::new();
    Svc::list(config, |service| {
        let described = &service.static_details;
        if !held(service.dynamic_details.as_ref()) {
            left.push((described.name().as_str().to_owned(), Left::Removing(*described.service_hash())));
        }
        CallbackProgression::Continue
    })?;
    // iceoryx2 lists no service that is still being made. The file that is to describe one may
    // be written by its owner until all of it is there, and by nobody from then on.
    let (global, files) = (&config.global, &config.global.service);
    let folder = PathBuf::from(global.root_path().to_string()).join(files.directory.to_string());
    let (begins, ends) = (global.prefix.to_string(), files.static_config_storage_suffix.to_string());
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let describes =
            file.file_name().to_str().is_some_and(|name| name.starts_with(&begins) && name.ends_with(&ends));
        if describes && file.metadata().is_ok_and(|file| !file.permissions().readonly()) {
            left.push((file.path().display().to_string(), Left::Making(file.path())));
        }
    }
    Ok(left)
}

/// Clear away every service on the machine that a program left unfinished as it ended, and say
/// which: each by its name, and one that was still being made, which has none yet, by the file
/// that was to describe it. A service that some program holds is left as it is.
///
/// This is `triq mend`. A service that a program was removing is got past whenever triq is
/// refused it; this clears away those that nobody has asked for since as well, and the ones
/// that a program was making, of which no runtime of that name starts until they are gone.
pub fn mend() -> Result<Vec<String>> {
    quiet_logs();
    // A node that is new, and so in no service.
    let ipc = NodeBuilder::new().signal_handling_mode(SignalHandlingMode::Disabled).create::<Svc>()?;
    let config = ipc.config();
    let found = left(config)?;
    if found.is_empty() {
        return Ok(Vec::new());
    }
    // A program that is making or removing one of them this moment is done in less than
    // iceoryx2 gives a program for it. What is still as it was after that, no program is at.
    std::thread::sleep(config.global.creation_timeout);
    let still: Vec<_> = left(config)?.into_iter().filter(|each| found.contains(each)).collect();
    for (_, how) in &still {
        match how {
            // Taking the new node out takes nothing out, and has iceoryx2 remove the service
            // if no program is in it.
            Left::Removing(service) => Svc::__internal_remove_node_from_service(ipc.id(), service, config)?,
            Left::Making(file) => std::fs::remove_file(file)?,
        }
    }
    let after = left(config)?;
    match still.iter().find(|each| after.contains(each)) {
        Some((called, _)) => Err(Error::Other(format!("{called} was left unfinished, and could not be cleared away"))),
        None => Ok(still.into_iter().map(|(called, _)| called).collect()),
    }
}

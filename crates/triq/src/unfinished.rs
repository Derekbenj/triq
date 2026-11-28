//! A service that a program was removing as it ended, and how triq gets past it.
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
//! Not got past is a service that a program was *making* as it ended. Of that there is only
//! an empty file, which iceoryx2 takes for a service that will be finished yet.
use crate::Result;
use crate::raw::{IpcNode, Svc};
use iceoryx2::prelude::{Service, ServiceName};
use iceoryx2::service::builder::event::{EventOpenError, EventOpenOrCreateError};
use iceoryx2::service::builder::publish_subscribe::{PublishSubscribeOpenError, PublishSubscribeOpenOrCreateError};
use iceoryx2::service::builder::request_response::{RequestResponseOpenError, RequestResponseOpenOrCreateError};
use iceoryx2::service::internal::ServiceInternal;
use iceoryx2::service::messaging_pattern::MessagingPattern;
use iceoryx2::service::service_hash::ServiceHash;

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
    Ok(open()?)
}

//! What the terminal draws in squares, as the page's arcade letters are made of squares: a
//! letter of the terminal holds two of them, one over the other.
use ratatui::style::Color;
use triq_serve::term::look::{DARK, LIGHT, mixed};
use triq_serve::term::squares::{self, Squares};

const RED: Color = Color::Rgb(200, 0, 0);
const BLUE: Color = Color::Rgb(0, 0, 200);

/// The letters of a line, each with the colour of its letter and of its ground.
fn cells(squares: &Squares, line: usize) -> Vec<(String, Option<Color>, Option<Color>)> {
    let line = &squares.lines()[line];
    line.spans.iter().map(|span| (span.content.to_string(), span.style.fg, span.style.bg)).collect()
}

#[test]
fn a_letter_holds_two_squares_one_over_the_other() {
    let mut squares = Squares::new(4, 3);
    squares.set(0, 0, RED);
    squares.set(1, 1, BLUE);
    squares.set(2, 0, RED);
    squares.set(2, 1, BLUE);
    // One that is outside the picture is not drawn.
    squares.set(9, 9, RED);
    // The upper square alone, the lower alone, one over the other, and neither: where there is
    // no square the ground is whatever it is drawn on.
    assert_eq!(
        cells(&squares, 0),
        [
            ("▀".to_owned(), Some(RED), None),
            ("▄".to_owned(), Some(BLUE), None),
            ("▀".to_owned(), Some(RED), Some(BLUE)),
            (" ".to_owned(), None, None),
        ]
    );
    // Three squares high is two lines: the last has nothing under its squares.
    assert_eq!(squares.lines().len(), 2);
    squares.set(3, 2, BLUE);
    assert_eq!(cells(&squares, 1)[3], ("▀".to_owned(), Some(BLUE), None));
}

#[test]
fn a_heading_is_its_letters_in_squares_each_with_its_side_behind_it() {
    let heading = squares::letters("it", [RED, BLUE]).expect("letters that have shapes");
    // Five squares high and the side under them: three lines. Each letter is three squares
    // wide here, with one between them, and one more for the side of the last.
    assert_eq!((heading.lines().len(), heading.wide()), (3, 8));
    // The face of the I begins at the upper left; its side is a square down and to the right,
    // where no face is over it.
    assert_eq!(heading.at(0, 0), Some(RED));
    assert_eq!(heading.at(3, 1), Some(BLUE));
    assert_eq!(heading.at(3, 0), None);
    // The T has no foot: under its stem is only the stem's side.
    assert_eq!((heading.at(5, 4), heading.at(4, 4), heading.at(6, 5)), (Some(RED), None, Some(BLUE)));
    // Small letters are drawn as capitals are; a letter that has no shape here makes it none.
    assert_eq!(squares::letters("IT", [RED, BLUE]), Some(heading));
    assert_eq!(squares::letters("it's", [RED, BLUE]), None);
    assert!(squares::letters("start a program", [RED, BLUE]).is_some_and(|heading| heading.wide() < 80));
}

#[test]
fn triqs_name_is_four_letters_each_in_its_colour_and_out_of_line_with_the_one_before() {
    let mut name = Squares::new(squares::NAME.0, squares::NAME.1);
    squares::name(&mut name, &DARK, (0, 0));
    let all: Vec<Color> = (0..squares::NAME.1)
        .flat_map(|y| (0..squares::NAME.0).map(move |x| (x, y)))
        .filter_map(|(x, y)| name.at(x, y))
        .collect();
    // Of each letter its face, and its side behind it.
    for letter in [DARK.pink, DARK.yellow, DARK.cyan, DARK.green] {
        assert!(letter[..2].iter().all(|colour| all.contains(colour)), "{letter:?}");
    }
    // It is small: no higher than four lines of letters, and a quarter as wide as a narrow window.
    assert!(squares::NAME.0 <= 25 && squares::NAME.1 <= 8, "{:?}", squares::NAME);
    // The T stands at the top, and the R a square lower.
    let top = |from: usize, to: usize| (0..squares::NAME.1).find(|y| (from..to).any(|x| name.at(x, *y).is_some()));
    assert_eq!((top(0, 5), top(6, 11)), (Some(0), Some(1)));
    let last = squares::NAME.1 - 1;
    assert!((0..squares::NAME.0).any(|x| name.at(x, last).is_some()), "it is no higher than it is said to be");
}

#[test]
fn the_graph_behind_the_top_thins_out_towards_the_name() {
    let mut top = Squares::new(120, 8);
    squares::graph(&mut top, &DARK);
    let column = |x: usize| (0..8).filter_map(|y| top.at(x, y)).collect::<Vec<_>>();
    // Nothing of it at the left edge, where the name is.
    assert!((0..5).all(|x| column(x).is_empty()));
    // At the right all of it shows: cards, and wires in the colours of the name, seen through.
    let right: Vec<Color> = (60..120).flat_map(column).collect();
    assert!(right.contains(&DARK.card));
    for wire in [DARK.pink[0], DARK.yellow[0], DARK.cyan[0], DARK.green[0]] {
        assert!(right.contains(&mixed(wire, DARK.top, DARK.wires)), "{wire:?}");
    }
    // Further left the same is fainter: nearer to the ground it is on.
    let left: Vec<Color> = (10..30).flat_map(column).collect();
    assert!(!left.is_empty() && !left.contains(&DARK.card));
}

#[test]
fn a_colour_that_is_partly_seen_through_is_between_it_and_what_is_under_it() {
    let (white, black) = (Color::Rgb(255, 255, 255), Color::Rgb(0, 0, 0));
    assert_eq!(mixed(white, black, 1.0), white);
    assert_eq!(mixed(white, black, 0.0), black);
    assert_eq!(mixed(Color::Rgb(200, 100, 0), black, 0.5), Color::Rgb(100, 50, 0));
}

/// How bright a colour is: 0 for black, 255 for white.
fn bright(colour: Color) -> f64 {
    match colour {
        Color::Rgb(r, g, b) => 0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b),
        _ => 0.0,
    }
}

#[test]
fn a_heading_is_written_in_what_stands_out_from_the_page_it_is_on() {
    // On the dark page: bright letters, with sides that fall back towards the page.
    for colours in [DARK.pink, DARK.yellow, DARK.cyan, DARK.green] {
        let [letters, sides] = DARK.heading(colours);
        assert!(bright(letters) > bright(sides) && bright(sides) > bright(DARK.bg), "{colours:?}");
    }
    // On the light page it is the other way about, or the letters would not be read: dark
    // letters, no more than half as bright as the page, and paler sides.
    for colours in [LIGHT.pink, LIGHT.yellow, LIGHT.cyan, LIGHT.green] {
        let [letters, sides] = LIGHT.heading(colours);
        assert!(bright(letters) < bright(sides) && bright(sides) < bright(LIGHT.bg), "{colours:?}");
        assert!(bright(letters) < 0.5 * bright(LIGHT.bg), "{colours:?} is too pale to read: {letters:?}");
    }
    // The same of what a line is typed after, which is letters in a colour.
    assert!(bright(LIGHT.prompt) < 0.5 * bright(LIGHT.well));
}

//! What the terminal draws in squares, as the page's arcade letters are made of squares: a
//! letter of the terminal holds two of them, one over the other, or eight finer ones where
//! the terminal can draw those.
use ratatui::style::Color;
use std::collections::BTreeSet;
use triq_serve::term::font;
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

#[test]
fn the_pages_letters_are_read_out_of_its_font_square_by_square() {
    let rows = |letter: char, scale: usize| -> Vec<String> {
        let filled = font::squares(letter, scale).expect("a letter of the font");
        let row = |y: usize| (0..8 * scale).map(|x| if filled.contains(&(x, y)) { '#' } else { '.' }).collect();
        (0..8 * scale).map(row).collect()
    };
    // The page's R: seven squares high in a room of eight by eight, its stems two squares wide.
    let once = rows('R', 1);
    assert_eq!(once, ["######..", "##...##.", "##...##.", "##..###.", "#####...", "##.###..", "##..###.", "........"]);
    // Twice as large, each of its squares is four.
    let twice = rows('R', 2);
    let same = |x: usize, y: usize| twice[y].as_bytes()[x] == once[y / 2].as_bytes()[x / 2];
    assert!((0..16).all(|y| (0..16).all(|x| same(x, y))), "{twice:#?}");
    // A space is a letter with nothing in it. What the font has no shape for is none.
    assert_eq!(font::squares(' ', 1), Some(Vec::new()));
    assert_eq!(font::squares('\u{4e2d}', 1), None);
}

#[test]
fn every_pattern_of_eight_squares_has_a_letter_of_its_own() {
    // Bit `2 * row + column` is set where a square is. Those that were letters before the
    // octants were: none and all, the halves and the quarters.
    let known = [(0, ' '), (255, '█'), (0b0000_1111, '▀'), (0b1111_0000, '▄'), (0b0101_0101, '▌'), (0b1010_1010, '▐')];
    for (pattern, letter) in known {
        assert_eq!(squares::octant(pattern), letter, "{pattern:#010b}");
    }
    assert_eq!([squares::octant(0b0000_0101), squares::octant(0b1010_0000)], ['▘', '▗']);
    // The octants themselves are in the order of their patterns, without those: the first is
    // the left square of the second row, and the last all but the upper left.
    assert_eq!([squares::octant(0b0000_0100), squares::octant(0b1111_1110)], ['\u{1CD00}', '\u{1CDE5}']);
    let all: BTreeSet<char> = (0..=255).map(squares::octant).collect();
    assert_eq!(all.len(), 256);
}

#[test]
fn a_letter_holds_eight_finer_squares_two_across_and_four_down() {
    let green = Color::Rgb(0, 0, 150);
    let mut squares = Squares::fine(10, 5);
    let mut fill = |from: usize, colours: [[Option<Color>; 2]; 4]| {
        for (y, row) in colours.into_iter().enumerate() {
            for (x, colour) in row.into_iter().enumerate() {
                colour.into_iter().for_each(|colour| squares.set(from + x, y, colour));
            }
        }
    };
    let (r, b, g) = (Some(RED), Some(BLUE), Some(green));
    // Its upper left square alone; and its left half.
    fill(0, [[r, None], [None, None], [None, None], [None, None]]);
    fill(2, [[r, None]; 4]);
    // Two colours and no ground: the one with the most squares, or the first of two with as
    // many, is the letter's colour, and the other its ground's.
    fill(4, [[r, r], [r, r], [b, b], [b, b]]);
    // A letter of the terminal has two colours. Three and no ground: the two with the most
    // squares stay, and the third is drawn as the one of them it is nearer to.
    fill(6, [[r, r], [r, r], [b, b], [b, g]]);
    // Three with the ground among them: the outline is kept before the shading. Every square
    // that has a colour is drawn, in the colour that has the most of them.
    fill(8, [[r, r], [r, b], [b, None], [None, None]]);
    assert_eq!(
        cells(&squares, 0),
        [
            ("\u{1CEA8}".to_owned(), Some(RED), None),
            ("▌".to_owned(), Some(RED), None),
            ("▀".to_owned(), Some(RED), Some(BLUE)),
            ("▀".to_owned(), Some(RED), Some(BLUE)),
            (squares::octant(0b0001_1111).to_string(), Some(RED), None),
        ]
    );
    // Five squares high is two lines, the second with squares only at its top.
    assert_eq!((squares.lines().len(), squares.letters_wide()), (2, 5));
    squares.set(0, 4, BLUE);
    assert_eq!(cells(&squares, 1)[0], ("\u{1CEA8}".to_owned(), Some(BLUE), None));
    // A picture of the larger squares is as many letters wide as it has squares.
    assert_eq!(Squares::new(10, 5).letters_wide(), 10);
}

#[test]
fn a_fine_heading_is_the_pages_own_letters_two_lines_high() {
    let heading = squares::fine_letters("running", RED).expect("letters of the font");
    // Each letter has a room of eight squares by eight: four letters of the terminal by two.
    assert_eq!((heading.lines().len(), heading.letters_wide()), (2, 28));
    // The R begins at the upper left, and all of it is in the heading's one colour: with
    // squares this fine a side behind the letters would be a third colour in a letter's room.
    let all: BTreeSet<String> = (0..16)
        .flat_map(|y| (0..56).map(move |x| (x, y)))
        .filter_map(|(x, y)| heading.at(x, y))
        .map(|colour| format!("{colour:?}"))
        .collect();
    assert_eq!((heading.at(0, 0), all.len()), (Some(RED), 1));
    assert_eq!(heading.at(6, 0), None, "the R is six squares wide at its top");
    // Small letters are drawn as capitals, as on the page; a letter the font has no shape for makes it none.
    assert_eq!(squares::fine_letters("RUNNING", RED), Some(heading));
    assert_eq!(squares::fine_letters("\u{4e2d}", RED), None);
}

#[test]
fn triqs_name_drawn_fine_is_the_pages_letters_each_over_the_edge_of_the_one_before() {
    let (wide, high) = squares::FINE_NAME;
    let mut name = Squares::fine(wide, high);
    squares::fine_name(&mut name, &DARK, (0, 0));
    let all: Vec<Color> =
        (0..high).flat_map(|y| (0..wide).map(move |x| (x, y))).filter_map(|(x, y)| name.at(x, y)).collect();
    // Of each letter its face, its side behind it, and behind that the deep of its colour.
    for letter in [DARK.pink, DARK.yellow, DARK.cyan, DARK.green] {
        assert!(letter.iter().all(|colour| all.contains(colour)), "{letter:?}");
    }
    // Five lines, as wide as the name in the larger squares is.
    assert_eq!((name.lines().len(), name.letters_wide()), (5, 27));
    // The T stands at the top, a square of the font in. The R stands two squares lower, and
    // begins under the end of the T's bar: each letter is over the edge of the one before it.
    assert_eq!(
        (name.at(2, 0), name.at(12, 0), name.at(12, 2)),
        (Some(DARK.pink[0]), Some(DARK.pink[0]), Some(DARK.yellow[0]))
    );
    // The T's side is a square down and to the right of its face, where the R is not over it.
    assert_eq!((name.at(14, 1), name.at(14, 2)), (Some(DARK.pink[1]), Some(DARK.yellow[0])));
    let last = high - 1;
    assert!((0..wide).any(|x| name.at(x, last).is_some()), "it is no higher than it is said to be");
}

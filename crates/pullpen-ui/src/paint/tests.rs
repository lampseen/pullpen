use super::*;
use crate::span::s;

#[test]
fn a_control_character_is_painted_as_a_blank_and_never_reaches_the_terminal() {
    let theme = Theme { palette: Palette::new(Tier::True), glyphs: Glyphs::Unicode };
    let area = Rect::new(0, 0, 8, 1);
    let mut buf = Buffer::empty(area);
    paint(&[vec![s("a\tb\nc\x1bd", Tok::Fg)]], &mut buf, area, &theme);
    let row: String = (0..8).map(|x| buf[(x, 0)].symbol()).collect();
    assert_eq!(row, "a b c d ");
}

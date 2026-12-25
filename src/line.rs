//! The line that text is typed into. It works like a text field in Chrome.
//!
//! Places in the text are counted in bytes and lie between whole characters as they are seen, each of which may
//! consist of several signs.

use crate::{
    sheet::{Sheet, Style},
    theme::{Color, Colors},
};
use gpui::{App, ClipboardItem, ShapedLine, Window, px, rgb};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

pub const STYLE: Style = Style::mono(15.0);
/// Width and height.
const CARET: (f32, f32) = (2.0, 18.0);
/// From the baseline up to the top of the caret and of what is selected.
const ASCENT: f32 = 14.3;
/// By how much letters and the caret may stick out of their place.
const MARGIN: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Back,
    Forward,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Character,
    /// Between spaces, `/` and `\`.
    Word,
    /// Between spaces.
    BigWord,
    Everything,
}

/// What keys do to a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Move(Direction, Step),
    Select(Direction, Step),
    SelectAll,
    Delete(Direction, Step),
    Copy,
    Cut,
    Paste,
    Undo,
    Redo,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct State {
    text: String,
    /// Where selecting started, the same as the cursor when nothing is selected.
    anchor: usize,
    cursor: usize,
}

/// A change that the next one may be undone together with, if the cursor stays where it has left it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Typed,
    /// By a character back. Only the same change goes together with it, and typing.
    DeletedBack,
}

#[derive(Debug, Default)]
pub struct Line {
    state: State,
    /// Before and after each change, in order.
    done: Vec<(State, State)>,
    /// What was undone, the last one first.
    undone: Vec<(State, State)>,
    last: Option<Change>,
    /// What the mouse was pressed on: by which step, and that piece of the text. Selecting with the mouse goes on from
    /// it.
    pressed: Option<(Step, Range<usize>)>,
    /// How much of the text is left of its place.
    scrolled: f32,
}

impl Line {
    /// With this text, of which so much from the beginning is selected.
    pub fn new(text: String, selected: usize) -> Self {
        Self { state: State { text, anchor: 0, cursor: selected }, ..Self::default() }
    }

    pub fn text(&self) -> &str {
        &self.state.text
    }

    /// Where it started and where the cursor is.
    pub fn selection(&self) -> (usize, usize) {
        (self.state.anchor, self.state.cursor)
    }

    fn selected(&self) -> Range<usize> {
        let (anchor, cursor) = self.selection();
        anchor.min(cursor)..anchor.max(cursor)
    }

    fn select(&mut self, anchor: usize, cursor: usize) {
        if self.selection() != (anchor, cursor) {
            (self.state.anchor, self.state.cursor) = (anchor, cursor);
            self.last = None;
        }
        self.pressed = None;
    }

    /// Where a step from the cursor leads: past what is between the words, then to the other end of the word.
    fn step(&self, direction: Direction, step: Step) -> usize {
        let (text, cursor) = (self.text(), self.state.cursor);
        let is_space = |character: &str| character.starts_with(char::is_whitespace);
        let is_between =
            |character: &str| is_space(character) || step == Step::Word && ["/", "\\"].contains(&character);
        let length = |characters: &mut dyn Iterator<Item = &str>| -> usize {
            let mut characters = characters.peekable();
            match step {
                Step::Character => characters.next().map_or(0, str::len),
                Step::Everything => characters.map(str::len).sum(),
                Step::Word | Step::BigWord => {
                    let mut length = 0;
                    while let Some(character) = characters.next_if(|character| is_between(character)) {
                        length += character.len();
                    }
                    length + characters.take_while(|character| !is_between(character)).map(str::len).sum::<usize>()
                }
            }
        };
        match direction {
            Direction::Back => cursor - length(&mut text[..cursor].graphemes(true).rev()),
            Direction::Forward => cursor + length(&mut text[cursor..].graphemes(true)),
        }
    }

    pub fn edit(&mut self, edit: Edit, cx: &mut App) {
        let selected = self.selected();
        match edit {
            Edit::Move(direction, Step::Character) if !selected.is_empty() => {
                let to = if direction == Direction::Back { selected.start } else { selected.end };
                self.select(to, to);
            }
            Edit::Move(direction, step) => {
                let to = self.step(direction, step);
                self.select(to, to);
            }
            Edit::Select(direction, step) => self.select(self.state.anchor, self.step(direction, step)),
            Edit::SelectAll => self.select(0, self.text().len()),
            Edit::Delete(direction, step) => self.delete(direction, step),
            Edit::Copy if selected.is_empty() => {}
            Edit::Copy => cx.write_to_clipboard(ClipboardItem::new_string(self.text()[selected].to_owned())),
            Edit::Cut => self.replace(selected, "", None, false),
            Edit::Paste => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let text = text.trim_end_matches(['\r', '\n']).replace("\r\n", " ").replace(['\r', '\n'], " ");
                    self.replace(selected, &text, None, false);
                }
            }
            Edit::Undo => {
                if let Some(change) = self.done.pop() {
                    self.change(change.0.clone(), None);
                    self.undone.push(change);
                }
            }
            Edit::Redo => {
                if let Some(change) = self.undone.pop() {
                    self.change(change.1.clone(), None);
                    self.done.push(change);
                }
            }
        }
    }

    pub fn type_text(&mut self, text: &str) {
        self.replace(self.selected(), text, Some(Change::Typed), self.last.is_some());
    }

    fn delete(&mut self, direction: Direction, step: Step) {
        let range = match direction {
            _ if !self.selected().is_empty() => self.selected(),
            Direction::Back => self.step(direction, step)..self.state.cursor,
            Direction::Forward => self.state.cursor..self.step(direction, step),
        };
        let (change, goes_together) = match (step, direction) {
            (Step::Character, Direction::Back) => (Change::DeletedBack, self.last == Some(Change::DeletedBack)),
            (Step::Character, Direction::Forward) => (Change::Typed, self.last.is_some()),
            _ => (Change::Typed, false),
        };
        self.replace(range, "", Some(change), goes_together);
    }

    /// Puts a text in the place of another. A change that goes together with the last one is undone with it.
    fn replace(&mut self, range: Range<usize>, text: &str, change: Option<Change>, goes_together: bool) {
        if range.is_empty() && text.is_empty() {
            return;
        }
        let cursor = range.start + text.len();
        let mut state = State { text: self.state.text.clone(), anchor: cursor, cursor };
        state.text.replace_range(range, text);
        match self.done.last_mut().filter(|_| goes_together) {
            Some((_, after)) => after.clone_from(&state),
            None => self.done.push((self.state.clone(), state.clone())),
        }
        self.undone.clear();
        self.change(state, change);
    }

    fn change(&mut self, state: State, last: Option<Change>) {
        (self.state, self.last, self.pressed) = (state, last, None);
    }

    /// The piece of the text that a click takes at this place: a space with the others around it, or a word.
    fn piece(&self, step: Step, at: usize) -> Range<usize> {
        let whole = 0..self.text().len();
        if step == Step::Everything {
            return whole;
        }
        let characters: Vec<(usize, &str)> = self.text().grapheme_indices(true).collect();
        let is_space = |(_, character): &(usize, &str)| character.starts_with(char::is_whitespace);
        let pieces = characters.chunk_by(|one, next| is_space(one) == is_space(next));
        let mut pieces = pieces.map(|piece| {
            let (last, character) = piece[piece.len() - 1];
            piece[0].0..last + character.len()
        });
        // What is right of the text belongs to its end.
        pieces.find(|piece| at < piece.end || piece.end == whole.end).unwrap_or(whole)
    }

    fn shape(&self, sheet: &Sheet, color: Color, window: &Window, cx: &App) -> ShapedLine {
        sheet.shape(self.text(), STYLE, color, window, cx)
    }

    /// What there is to take so far from where the line starts.
    fn at(&self, step: Step, x: f32, sheet: &Sheet, window: &Window, cx: &App) -> Range<usize> {
        let line = self.shape(sheet, 0, window, cx);
        let x = px((x + self.scrolled) * sheet.scale);
        let mut characters =
            self.text().grapheme_indices(true).map(|(start, character)| start..start + character.len());
        let under = characters.find(|character| x < line.x_for_index(character.end));
        let end = self.text().len();
        if step != Step::Character {
            return self.piece(step, under.map_or(end, |character| character.start));
        }
        let nearest = under.map_or(end, |Range { start, end }| {
            let middle = (line.x_for_index(start) + line.x_for_index(end)) / 2.0;
            if x < middle { start } else { end }
        });
        nearest..nearest
    }

    /// The first click of a row puts the cursor, the second takes a word, the third everything. With `goes_on` it
    /// selects up to there.
    pub fn press(&mut self, x: f32, (clicks, goes_on): (usize, bool), sheet: &Sheet, window: &Window, cx: &App) {
        if goes_on {
            return self.drag(x, sheet, window, cx);
        }
        let step = match clicks {
            0 | 1 => Step::Character,
            2 => Step::BigWord,
            _ => Step::Everything,
        };
        let piece = self.at(step, x, sheet, window, cx);
        self.select(piece.start, piece.end);
        self.pressed = Some((step, piece));
    }

    /// Selects up to there from what the mouse was pressed on, or from where the keys started to select.
    pub fn drag(&mut self, x: f32, sheet: &Sheet, window: &Window, cx: &App) {
        let anchor = self.state.anchor;
        let (step, first) = self.pressed.clone().unwrap_or((Step::Character, anchor..anchor));
        let piece = self.at(step, x, sheet, window, cx);
        if piece.start < first.start {
            self.select(first.end, piece.start);
        } else {
            self.select(first.start, piece.end);
        }
        self.pressed = Some((step, first));
    }

    /// Paints it from the left end of the baseline on. While keys type, with the caret or what is selected, moved so
    /// that the cursor is seen; otherwise the beginning is.
    pub fn paint(
        &mut self,
        (left, baseline): (f32, f32),
        width: f32,
        types: bool,
        colors: Colors,
        sheet: &Sheet,
        window: &mut Window,
        cx: &mut App,
    ) {
        let line = self.shape(sheet, colors.text, window, cx);
        let x = |index: usize| sheet.length(line.x_for_index(index));
        let (end, cursor) = (self.text().len(), self.state.cursor);
        // At the end it stands apart from the last letter, elsewhere in the middle between two.
        let caret = if cursor == end { x(cursor) + 1.0 } else { x(cursor) - 1.0 };
        self.scrolled = if types {
            let furthest = (x(end) + 1.0 + CARET.0 - width).max(0.0);
            self.scrolled.clamp(caret + CARET.0 - width, caret.max(0.0)).min(furthest).max(0.0)
        } else {
            0.0
        };
        let (start, top) = (left - self.scrolled, baseline - ASCENT);
        let place = (left - MARGIN, baseline - 2.0 * CARET.1, width + 2.0 * MARGIN, 3.0 * CARET.1);
        sheet.inside(place, window, |window| {
            sheet.line(&line, (start, baseline), window, cx);
            let selected = self.selected();
            if types && selected.is_empty() {
                caret_at(start + caret, top, colors, sheet, window);
            } else if types {
                let (from, to) = (start + x(selected.start), start + x(selected.end));
                sheet.fill((from, top, to - from, CARET.1), 0.0, rgb(colors.text), window);
                let line = self.shape(sheet, colors.background, window, cx);
                sheet.inside((from, place.1, to - from, place.3), window, |window| {
                    sheet.line(&line, (start, baseline), window, cx);
                });
            }
        });
    }
}

fn caret_at(x: f32, top: f32, colors: Colors, sheet: &Sheet, window: &mut Window) {
    sheet.fill((x, top, CARET.0, CARET.1), 0.0, rgb(colors.text), window);
}

/// The caret of an empty line where a word stands that is not typed: before that word.
pub fn paint_caret_before((left, baseline): (f32, f32), colors: Colors, sheet: &Sheet, window: &mut Window) {
    caret_at(left - CARET.0 - 1.0, baseline - ASCENT, colors, sheet, window);
}

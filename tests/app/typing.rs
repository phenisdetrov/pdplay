//! Lines that keys type into, written as `ab|cde` with the cursor, or `ab[cd]e` when `cd` is selected, with `<` at the
//! end when the cursor is before it.

use super::App;
use pdplay::line::Line;

impl App {
    /// With the filter of the file tree typed into.
    pub fn typing() -> Self {
        let mut app = Self::without_file();
        app.keys("tab f");
        app
    }

    #[track_caller]
    pub fn line(&mut self) -> String {
        let write = |line: &Line| {
            let (text, (anchor, cursor)) = (line.text(), line.selection());
            let (start, end) = (anchor.min(cursor), anchor.max(cursor));
            if start == end {
                return format!("{}|{}", &text[..start], &text[end..]);
            }
            let mark = if cursor < anchor { "<" } else { "" };
            format!("{}[{}]{}{mark}", &text[..start], &text[start..end], &text[end..])
        };
        self.tree(|tree| write(tree.line().expect("keys do not type")))
    }

    /// Empties the filter, which forgets everything about its line, and brings it to this.
    #[track_caller]
    pub fn set_line(&mut self, wanted: &str) {
        self.keys("escape lshift+f f");
        let (line, is_back) = (wanted.trim_end_matches('<'), wanted.ends_with('<'));
        self.set_clipboard(&line.replace(['|', '[', ']'], ""));
        self.key("lctrl+v");
        let place = |mark| line.find(mark).map(|at| line[..at].replace('[', "").chars().count());
        let start = place('|').or(place('[')).expect("there is no cursor");
        let end = place(']').unwrap_or(start);
        self.key("lctrl+q");
        let (first, step) = if is_back { (end, "lshift+left") } else { (start, "lshift+right") };
        (0..first).for_each(|_| self.key("right"));
        (start..end).for_each(|_| self.key(step));
        assert_eq!(self.line(), wanted);
    }

    /// Checks what the line becomes after each of the keys: `left a|bc, shift+right a[b]c`. `_` stands for a space.
    #[track_caller]
    pub fn assert_steps(&mut self, steps: &str) {
        for step in steps.split(", ") {
            let (keys, expected) = step.trim().split_once(' ').unwrap();
            self.key(
                &["ctrl", "shift", "alt"]
                    .iter()
                    .fold(keys.to_owned(), |keys, name| keys.replace(name, &format!("l{name}"))),
            );
            assert_eq!(self.line(), expected.replace('_', " "), "{keys} of {steps}");
        }
    }

    /// The same from this line on.
    #[track_caller]
    pub fn assert_line(&mut self, from: &str, steps: &str) {
        self.set_line(from);
        self.assert_steps(steps);
    }
}

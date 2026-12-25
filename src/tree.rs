//! The file tree: the open folder, its parent folder and the filter, in a box over everything else.
//!
//! Its coordinates are those of mockups/tree.svg.

use crate::{
    files::{self, Trash},
    folder::{Changed, ContentFilter, Folder, Item, Known, locate, straighten},
    launch::Launch,
    line::{self, Edit, Line},
    rows::{Rows, follow_name},
    sheet::{Area, Edge, FAR, NEAR, Sheet, Style, contains},
    theme::{Color, Colors},
    watch::Renaming,
};
use gpui::*;
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    io::{self, ErrorKind},
    mem,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

const SIZE: (f32, f32) = (800.0, 488.0);
const BOX: Area = (0.0, 0.0, SIZE.0, SIZE.1);
const PADDING: f32 = 20.0;
const ROW: f32 = 32.0;
const ICON: f32 = 20.0;
/// From the icon to the name.
const NAME_X: f32 = 28.0;
/// The mark of the open file.
const MARK: f32 = 4.0;
const BASELINE: f32 = 21.3;
const TEXT: Style = line::STYLE;
const PARENT: Place = Place { left: 1.0, width: 271.0, icon: 32.0, end: 248.0, rows: 14 };
const OPEN: Place = Place { left: 273.0, width: 526.0, icon: 296.0, end: 768.0, rows: 13 };
const RULE_X: f32 = 272.0;
const FILTER_Y: f32 = 436.0;
const FILTER: Area = (OPEN.left, FILTER_Y, OPEN.width, SIZE.1 - FILTER_Y);
const FILTER_BASELINE: f32 = FILTER_Y + 31.3;
const LINE_X: f32 = OPEN.icon + NAME_X;
const LINE_WIDTH: f32 = OPEN.end - LINE_X;
/// Between a question and its answers.
const GAP: f32 = 24.0;

/// A line that is dragged beyond its edge moves once in this time, as in Chrome.
const LINE_SCROLLS: Duration = Duration::from_millis(50);

/// Where a column is.
struct Place {
    left: f32,
    width: f32,
    icon: f32,
    /// Where the names end.
    end: f32,
    /// How many there are.
    rows: usize,
}

/// What the tree wants from the window.
pub enum Event {
    Open(PathBuf),
    Renamed { from: PathBuf, to: PathBuf },
}

impl EventEmitter<Event> for Tree {}

#[derive(Default)]
struct Column {
    path: PathBuf,
    /// `None` until it is known which one, and above the topmost folder.
    folder: Option<(Entity<Folder>, Subscription)>,
    rows: Rows,
    /// How many items are above the first row.
    scrolled: usize,
}

impl Column {
    fn sift(&mut self, filter: &str, cx: &App) {
        if let Some((folder, _)) = &self.folder {
            self.rows.sift(&folder.read(cx).items, filter);
        }
    }

    fn follow(&mut self, renamed: &[Renaming], filter: &str, cx: &App) {
        if let Some((folder, _)) = &self.folder {
            let folder = folder.read(cx);
            self.rows.follow(&folder.items, folder.is_whole, renamed, filter);
        }
    }

    /// Scrolls no more than it takes to see this item outside of the edges that fade out.
    fn scroll_to(&mut self, index: usize, rows: usize) {
        let furthest = self.rows.items.len().saturating_sub(rows);
        let highest = index.saturating_sub(1).min(furthest);
        let lowest = (index + 2).saturating_sub(rows).min(furthest);
        self.scrolled = self.scrolled.clamp(lowest, highest);
    }
}

/// The path of what was at `path` before an item was renamed, `None` when it is the same.
pub fn moved(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    // A path joined with an empty one would end with a slash.
    Some(to.iter().chain(path.strip_prefix(from).ok()?).collect())
}

/// What has the keyboard.
pub enum Mode {
    /// The open folder itself.
    Browsing,
    Filtering,
    /// A new name is typed in the place of this item.
    Renaming(Arc<Item>, Line),
    /// Whether to move this item to the trash.
    Trashing(Arc<Item>),
    /// Whether to move the one to the trash that has the new name.
    Replacing(Arc<Item>, Line),
}

pub struct Tree {
    content_filter: ContentFilter,
    known: Known,
    trash: Trash,
    /// The folders to go to, never none.
    goto_path: Vec<PathBuf>,
    /// The keys that say yes and no to a question.
    keys: [Option<String>; 2],
    parent: Column,
    open: Column,
    /// What was selected last in the folders that have been open.
    last: HashMap<PathBuf, Arc<Item>>,
    filter: Line,
    mode: Mode,
    /// Why the last item was not renamed or moved to the trash, until the next key or press.
    failure: Option<String>,
    /// The part of a step that the wheel was turned down by since the selection moved.
    turned: f32,
    /// The item of the open folder that a mouse button was pressed on.
    pressed: Option<(MouseButton, Arc<Item>)>,
    /// Where the mouse is while it drags the line, and what goes on with that while it stays there.
    dragged: Option<(Point<Pixels>, Task<()>)>,
    _locating: Task<()>,
}

impl Tree {
    /// Opens in the folder of the file of this launch.
    pub fn new(
        launch: Launch,
        (content_filter, known): (ContentFilter, Known),
        trash: Trash,
        goto_path: Vec<PathBuf>,
        keys: [Option<String>; 2],
        cx: &mut Context<Self>,
    ) -> Self {
        // The window does not wait for the disk.
        let located = cx.background_spawn(async move {
            match locate(&launch) {
                Some((folder, file)) => (folder, Some(Arc::new(Item::new(file, false)))),
                None => (straighten(&launch.wd), None),
            }
        });
        let locating = cx.spawn(async move |tree, cx| {
            let (folder, file) = located.await;
            let _ = tree.update(cx, |tree, cx| tree.go_to(folder, file, cx));
        });
        Self {
            content_filter,
            known,
            trash,
            goto_path,
            keys,
            parent: Column::default(),
            open: Column::default(),
            last: HashMap::new(),
            filter: Line::default(),
            mode: Mode::Browsing,
            failure: None,
            turned: 0.0,
            pressed: None,
            dragged: None,
            _locating: locating,
        }
    }

    // ---- what is there

    pub fn mode(&self) -> &Mode {
        &self.mode
    }

    /// The path of the open folder.
    pub fn path(&self) -> &Path {
        &self.open.path
    }

    pub fn content_filter(&self) -> ContentFilter {
        self.content_filter
    }

    /// The names in the right column, also those that are scrolled away.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.open.rows.items.iter().map(|item| item.label.as_str())
    }

    pub fn parent_names(&self) -> impl Iterator<Item = &str> {
        self.parent.rows.items.iter().map(|item| item.label.as_str())
    }

    pub fn selected(&self) -> Option<&Item> {
        self.open.rows.selected().map(|item| &**item)
    }

    /// What stands in the place of the filter: why something failed, or a question as the name of an item and what is
    /// before it and after it.
    pub fn told(&self) -> Option<[&str; 3]> {
        match &self.mode {
            _ if self.failure.is_some() => Some(["", self.failure.as_deref()?, ""]),
            Mode::Trashing(item) => Some(["move ", &item.label, " to trash?"]),
            Mode::Replacing(_, line) => Some(["", line.text(), " exists, replace it?"]),
            Mode::Browsing | Mode::Filtering | Mode::Renaming(..) => None,
        }
    }

    /// The line that keys type into.
    pub fn line(&self) -> Option<&Line> {
        match &self.mode {
            Mode::Filtering => Some(&self.filter),
            Mode::Renaming(_, line) => Some(line),
            Mode::Browsing | Mode::Trashing(_) | Mode::Replacing(..) => None,
        }
    }

    // ---- typing

    fn line_mut(&mut self) -> Option<&mut Line> {
        match &mut self.mode {
            Mode::Filtering => Some(&mut self.filter),
            Mode::Renaming(_, line) => Some(line),
            Mode::Browsing | Mode::Trashing(_) | Mode::Replacing(..) => None,
        }
    }

    pub fn type_text(&mut self, text: &str, cx: &App) {
        if let Some(line) = self.line_mut() {
            line.type_text(text);
        }
        self.open.sift(self.filter.text(), cx);
    }

    pub fn edit(&mut self, edit: Edit, cx: &mut App) {
        if let Some(line) = self.line_mut() {
            line.edit(edit, cx);
        }
        self.open.sift(self.filter.text(), cx);
    }

    pub fn show_filter(&mut self) {
        self.mode = Mode::Filtering;
    }

    /// Stops typing. What is typed into the filter stays, an item keeps its name.
    pub fn stop_typing(&mut self) {
        self.mode = Mode::Browsing;
    }

    pub fn reset_filter(&mut self, cx: &App) {
        self.filter = Line::default();
        self.open.sift("", cx);
    }

    // ---- moving through the folders

    /// Moves the selection by so many items, up to the first and the last one.
    pub fn select_further(&mut self, items: isize) {
        let last = self.open.rows.items.len().saturating_sub(1);
        self.open.rows.select(self.open.rows.selected_index().saturating_add_signed(items).min(last));
    }

    /// Reads a folder and goes along with it from then on.
    fn read(&self, path: &Path, cx: &mut Context<Self>) -> (Entity<Folder>, Subscription) {
        let folder = cx.new(|cx| Folder::new(path.to_owned(), self.content_filter, self.known.clone(), cx));
        let changes = cx.subscribe(&folder, |tree, folder, Changed(renamed), cx| {
            if tree.open.folder.as_ref().is_some_and(|(open, _)| *open == folder) {
                tree.follow(renamed, cx);
            } else {
                tree.parent.follow(renamed, "", cx);
            }
            cx.notify();
        });
        (folder, changes)
    }

    /// A column with the items of a folder.
    fn column(&self, path: &Path, wanted: Option<Arc<Item>>, cx: &mut Context<Self>) -> Column {
        Column { path: path.to_owned(), folder: Some(self.read(path, cx)), rows: Rows::new(wanted), scrolled: 0 }
    }

    fn column_above(&self, path: &Path, cx: &mut Context<Self>) -> Column {
        let Some(above) = path.parent() else { return Column::default() };
        let own = path.file_name().map(|name| Arc::new(Item::new(name.to_owned(), true)));
        self.column(above, own, cx)
    }

    /// Remembers what is selected before another folder is opened.
    fn leave(&mut self, cx: &App) {
        if let Some(item) = self.open.rows.selected() {
            self.last.insert(self.open.path.clone(), item.clone());
        }
        self.reset_filter(cx);
    }

    fn go_to(&mut self, path: PathBuf, wanted: Option<Arc<Item>>, cx: &mut Context<Self>) {
        self.open = self.column(&path, wanted, cx);
        self.parent = self.column_above(&path, cx);
        cx.notify();
    }

    /// Opens the folder to go to that comes after the open one, or the first one.
    pub fn go_to_next(&mut self, cx: &mut Context<Self>) {
        let open = self.goto_path.iter().position(|path| *path == self.open.path);
        let mut after = self.goto_path.iter().cycle().skip(open.map_or(0, |open| open + 1)).take(self.goto_path.len());
        if let Some(path) = after.find(|path| **path != self.open.path).cloned() {
            self.leave(cx);
            let wanted = self.last.get(&path).cloned();
            self.go_to(path, wanted, cx);
        }
    }

    /// Shows other items of the same folders.
    pub fn set_content_filter(&mut self, filter: ContentFilter, cx: &mut Context<Self>) {
        self.content_filter = filter;
        if self.open.folder.is_some() {
            self.open.rows.start_anew();
            self.open.folder = Some(self.read(&self.open.path, cx));
            self.parent = self.column_above(&self.open.path, cx);
        }
    }

    pub fn go_out(&mut self, cx: &mut Context<Self>) {
        if self.parent.folder.is_some() {
            self.leave(cx);
            let above = self.column_above(&self.parent.path, cx);
            self.open = mem::replace(&mut self.parent, above);
            self.open.scrolled = 0;
        }
    }

    /// Opens the selected folder.
    pub fn go_in(&mut self, cx: &mut Context<Self>) {
        let Some(item) = self.open.rows.selected().filter(|item| item.is_folder).cloned() else { return };
        self.open.rows.hold();
        self.leave(cx);
        let path = self.open.path.join(&item.name);
        let folder = self.column(&path, self.last.get(&path).cloned(), cx);
        self.parent = mem::replace(&mut self.open, folder);
        self.parent.scrolled = 0;
    }

    /// Opens the selected file.
    pub fn open(&self, cx: &mut Context<Self>) {
        if let Some(item) = self.open.rows.selected().filter(|item| !item.is_folder) {
            cx.emit(Event::Open(self.open.path.join(&item.name)));
        }
    }

    // ---- changing items

    /// The selected item, which stays selected from now on.
    fn take_selected(&mut self) -> Option<Arc<Item>> {
        self.open.rows.hold();
        self.open.rows.selected().cloned()
    }

    /// Asks whether to move the selected item to the trash.
    pub fn trash(&mut self) {
        if let Some(item) = self.take_selected() {
            self.mode = Mode::Trashing(item);
        }
    }

    /// Makes a line of the name of the selected item, with the name selected without its extension.
    pub fn rename(&mut self) {
        if let Some(item) = self.take_selected() {
            let stem = Path::new(&item.label).file_stem().filter(|_| !item.is_folder);
            let line = Line::new(item.label.clone(), stem.map_or(item.label.len(), OsStr::len));
            self.mode = Mode::Renaming(item, line);
        }
    }

    /// Gives the item the typed name, or asks when that is taken.
    pub fn apply_name(&mut self, cx: &mut Context<Self>) {
        let (item, line) = match mem::replace(&mut self.mode, Mode::Browsing) {
            Mode::Renaming(item, line) => (item, line),
            mode => return self.mode = mode,
        };
        if line.text() == item.label {
            return;
        }
        let (from, name) = (self.open.path.join(&item.name), OsString::from(line.text()));
        match files::rename(&from, &name) {
            Ok(to) => {
                let renamed = |(folder, item): (PathBuf, _)| (moved(&folder, &from, &to).unwrap_or(folder), item);
                self.last = mem::take(&mut self.last).into_iter().map(renamed).collect();
                self.change_item(item.name.clone(), Some(name), cx);
                cx.emit(Event::Renamed { from, to });
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => self.mode = Mode::Replacing(item, line),
            Err(error) => {
                self.mode = Mode::Renaming(item, line);
                self.fail(&error);
            }
        }
    }

    pub fn answer(&mut self, yes: bool, cx: &mut Context<Self>) {
        match mem::replace(&mut self.mode, Mode::Browsing) {
            Mode::Trashing(item) if yes => {
                self.throw_away(item.name.clone(), cx);
            }
            Mode::Trashing(_) => {}
            Mode::Replacing(item, line) => {
                let is_free = yes && self.throw_away(line.text().into(), cx);
                self.mode = Mode::Renaming(item, line);
                if is_free {
                    self.apply_name(cx);
                }
            }
            mode => self.mode = mode,
        }
    }

    /// Tells whether the item is in the trash now.
    fn throw_away(&mut self, name: OsString, cx: &mut Context<Self>) -> bool {
        let thrown = self.trash.throw_away(&self.open.path.join(&name));
        match &thrown {
            Ok(()) => self.change_item(name, None, cx),
            Err(error) => self.fail(error),
        }
        thrown.is_ok()
    }

    /// Shows at once what has become of an item, before the system tells about it.
    fn change_item(&mut self, name: OsString, new: Option<OsString>, cx: &mut Context<Self>) {
        if let Some((folder, _)) = &self.open.folder {
            let renamed = folder.update(cx, |folder, _| folder.change(name, new));
            self.follow(&renamed, cx);
        }
    }

    /// Goes along with the open folder. What is typed or asked goes with its item and ends when that one is gone.
    fn follow(&mut self, renamed: &[Renaming], cx: &App) {
        self.open.follow(renamed, self.filter.text(), cx);
        let (Mode::Renaming(item, _) | Mode::Trashing(item) | Mode::Replacing(item, _)) = &mut self.mode else {
            return;
        };
        let name = follow_name(&item.name, renamed);
        let items = self.open.folder.iter().flat_map(|(folder, _)| &folder.read(cx).items);
        match items.into_iter().find(|item| item.name == name) {
            Some(found) => *item = found.clone(),
            None => self.mode = Mode::Browsing,
        }
    }

    fn fail(&mut self, error: &io::Error) {
        // The number in the end is for programs.
        let text = error.to_string();
        self.failure = Some(text.split(" (os error").next().unwrap_or_default().to_owned());
    }

    pub fn forget_failure(&mut self) {
        self.failure = None;
    }

    // ---- the mouse

    fn sheet(window: &Window) -> Sheet {
        Sheet::in_the_middle(SIZE, window)
    }

    pub fn covers(position: Point<Pixels>, window: &Window) -> bool {
        contains(BOX, Self::sheet(window).locate(position))
    }

    fn selected_row(&self) -> Area {
        let row = self.open.rows.selected_index().saturating_sub(self.open.scrolled);
        (OPEN.left, PADDING + row as f32 * ROW, OPEN.width, ROW)
    }

    /// Whether a click there puts the cursor into a line.
    pub fn has_line_at(&self, position: Point<Pixels>, window: &Window) -> bool {
        let at = Self::sheet(window).locate(position);
        let is_name = matches!(self.mode, Mode::Renaming(..)) && contains(self.selected_row(), at);
        is_name || self.told().is_none() && contains(FILTER, at)
    }

    fn item_at(&self, position: Point<Pixels>, window: &Window) -> Option<usize> {
        let (x, y) = Self::sheet(window).locate(position);
        let is_there = contains((OPEN.left, PADDING, OPEN.width, OPEN.rows as f32 * ROW), (x, y));
        let index = is_there.then(|| ((y - PADDING) / ROW) as usize + self.open.scrolled)?;
        (index < self.open.rows.items.len()).then_some(index)
    }

    /// What is typed or asked ends, as with no.
    pub fn press_elsewhere(&mut self) {
        self.mode = Mode::Browsing;
    }

    pub fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let at = Self::sheet(window).locate(event.position);
        self.mode = match mem::replace(&mut self.mode, Mode::Browsing) {
            Mode::Renaming(item, line) | Mode::Replacing(item, line) if contains(self.selected_row(), at) => {
                Mode::Renaming(item, line)
            }
            _ if event.button == MouseButton::Left && contains(FILTER, at) => Mode::Filtering,
            _ => {
                let item = self.item_at(event.position, window).map(|index| self.open.rows.items[index].clone());
                self.pressed = item.map(|item| (event.button, item));
                return;
            }
        };
        if event.button == MouseButton::Left {
            let press = (event.click_count, event.modifiers.shift);
            let sheet = Self::sheet(window);
            if let Some(line) = self.line_mut() {
                line.press(at.0 - LINE_X, press, &sheet, window, cx);
            }
            self.dragged = Some((event.position, Self::keep_dragging(window, cx)));
        }
    }

    /// Beyond an edge, a mouse that stays there brings more of a long line.
    fn keep_dragging(window: &Window, cx: &Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |tree, cx| {
            loop {
                let drag = |tree: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    tree.drag_line(window, cx);
                    cx.notify();
                };
                if tree.update_in(cx, drag).is_err() {
                    return;
                }
                cx.background_executor().timer(LINE_SCROLLS).await;
            }
        })
    }

    fn drag_line(&mut self, window: &Window, cx: &App) {
        if let Some((position, _)) = self.dragged {
            let sheet = Self::sheet(window);
            let x = sheet.locate(position).0 - LINE_X;
            if let Some(line) = self.line_mut() {
                line.drag(x, &sheet, window, cx);
            }
        }
    }

    pub fn drag(&mut self, position: Point<Pixels>, window: &Window, cx: &App) {
        if let Some((last, _)) = &mut self.dragged {
            *last = position;
            self.drag_line(window, cx);
        }
    }

    /// The button was released where nobody saw it.
    pub fn let_go(&mut self) {
        (self.pressed, self.dragged) = (None, None);
    }

    /// A click selects an item. On the selected one it opens it, with the right button it renames it.
    pub fn release(&mut self, button: MouseButton, position: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        self.dragged = None;
        let Some((_, pressed)) = self.pressed.take_if(|(pressed, _)| *pressed == button) else { return };
        let Some(index) = self.item_at(position, window).filter(|at| self.open.rows.items[*at].name == pressed.name)
        else {
            return;
        };
        let was_selected = index == self.open.rows.selected_index();
        match button {
            MouseButton::Left if was_selected => {
                self.open(cx);
                self.go_in(cx);
            }
            MouseButton::Left => self.open.rows.select(index),
            MouseButton::Right => {
                self.open.rows.select(index);
                self.rename();
            }
            _ => {}
        }
    }

    /// Moves the selection by an item for each whole step that the wheel is turned down.
    pub fn turn_wheel(&mut self, down: f32) {
        // What is typed or asked is about the selected item.
        if !matches!(self.mode, Mode::Browsing | Mode::Filtering) {
            return;
        }
        // A turn back starts from the beginning.
        self.turned = if self.turned * down < 0.0 { down } else { self.turned + down };
        // Many small parts add up to a little less than a whole.
        let steps = (self.turned + 1e-3 * down.signum()).trunc();
        self.turned -= steps;
        self.select_further(steps as isize);
    }

    // ---- how it looks

    /// `file` is the path of the open file, `cursor` where the mouse is.
    pub fn paint(
        &mut self,
        file: Option<&Path>,
        cursor: Option<Point<Pixels>>,
        colors: Colors,
        window: &mut Window,
        cx: &mut App,
    ) {
        let sheet = Self::sheet(window);
        sheet.float(BOX, &[FAR, NEAR], colors, window, |window| {
            let Colors { background, surface, raised, line, fill, dim, text, .. } = colors;
            sheet.fill((PARENT.left, 0.0, PARENT.width, SIZE.1), 0.0, rgb(background), window);
            sheet.fill((RULE_X, 0.0, 1.0, SIZE.1), 0.0, rgb(line), window);
            let marked = self.parent.rows.wanted_index();
            self.parent.scroll_to(marked.unwrap_or(0), PARENT.rows);
            let look = Look {
                place: PARENT,
                ground: background,
                name: dim,
                folder: fill,
                file: fill,
                mark: raised,
                marked: (TEXT, text),
                open: colors.accent,
            };
            look.paint(&self.parent, marked, None, file, &sheet, window, cx);

            let selected = self.open.rows.selected_index();
            self.open.scroll_to(selected, OPEN.rows);
            let hovered = cursor.and_then(|cursor| self.item_at(cursor, window));
            if let Some(index) = hovered.filter(|index| *index != selected) {
                let row = index - self.open.scrolled;
                sheet.fill((OPEN.left, PADDING + row as f32 * ROW, OPEN.width, ROW), 0.0, rgb(raised), window);
            }
            let look = Look {
                place: OPEN,
                ground: surface,
                name: text,
                folder: text,
                file: fill,
                mark: text,
                marked: (TEXT.weight(FontWeight::SEMIBOLD), background),
                open: colors.accent,
            };
            let line_ground = matches!(self.mode, Mode::Renaming(..)).then_some(background);
            look.paint(&self.open, Some(selected), line_ground, file, &sheet, window, cx);
            let row = self.selected_row();
            if let Mode::Renaming(_, line) = &mut self.mode {
                line.paint((LINE_X, row.1 + BASELINE), LINE_WIDTH, true, colors, &sheet, window, cx);
            }

            sheet.fill(FILTER, 0.0, rgb(background), window);
            sheet.fill((OPEN.left, FILTER_Y, OPEN.width, 1.0), 0.0, rgb(line), window);
            if self.told().is_some() {
                self.paint_told(colors, &sheet, window, cx);
            } else {
                self.paint_filter(colors, &sheet, window, cx);
            }
        });
    }

    fn paint_told(&self, colors: Colors, sheet: &Sheet, window: &mut Window, cx: &mut App) {
        let Some([before, name, after]) = self.told() else { return };
        let bold = (TEXT.weight(FontWeight::BOLD), colors.text);
        let answers = [("yes", "   "), ("no", "")].into_iter().zip(&self.keys).flat_map(|((answer, gap), key)| {
            let key = key.as_ref().map(|key| format!("{key} ")).unwrap_or_default();
            [(key, bold), (format!("{answer}{gap}"), (TEXT, colors.dim))]
        });
        let answers: Vec<(String, (Style, Color))> = answers.filter(|_| self.failure.is_none()).collect();
        let width = |text: &str| TEXT.width(text, window, cx);
        let (left, right) = (OPEN.icon, OPEN.end);
        let mut x = right - answers.iter().map(|(text, _)| width(text)).sum::<f32>();
        let end = if answers.is_empty() { right } else { x - GAP };
        let name = TEXT.cut(name, end - left - width(before) - width(after), window, cx);
        let question = format!("{before}{name}{after}");
        sheet.text(&question, (left, FILTER_BASELINE), (TEXT, colors.text), window, cx);
        for (text, look) in answers {
            x = sheet.text(&text, (x, FILTER_BASELINE), look, window, cx);
        }
    }

    fn paint_filter(&mut self, colors: Colors, sheet: &Sheet, window: &mut Window, cx: &mut App) {
        let types = matches!(self.mode, Mode::Filtering);
        let is_empty = self.filter.text().is_empty();
        let color = if is_empty { colors.dim } else { colors.text };
        sheet.icon("icons/filter.svg", (OPEN.icon, FILTER_Y + 16.0, ICON, ICON), color, window, cx);
        let start = (LINE_X, FILTER_BASELINE);
        if !is_empty {
            return self.filter.paint(start, LINE_WIDTH, types, colors, sheet, window, cx);
        }
        sheet.text("filter", start, (TEXT, color), window, cx);
        if types {
            line::paint_caret_before(start, colors, sheet, window);
        }
    }
}

/// How the rows of a column look.
struct Look {
    place: Place,
    /// Under all of them.
    ground: Color,
    name: Color,
    /// The icons.
    folder: Color,
    file: Color,
    /// What lies under the marked item, and everything on it.
    mark: Color,
    marked: (Style, Color),
    /// The mark of the open file.
    open: Color,
}

impl Look {
    /// `open` is the path of the open file. With `line_ground` the marked item is a line that keys type into: it has a
    /// frame and this color, and its name is not painted.
    fn paint(
        &self,
        column: &Column,
        mark: Option<usize>,
        line_ground: Option<Color>,
        open: Option<&Path>,
        sheet: &Sheet,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Place { left, width, icon: icon_x, end, rows } = self.place;
        let name_x = icon_x + NAME_X;
        let open = open.filter(|open| open.parent() == Some(&column.path)).and_then(Path::file_name);
        let shown = column.rows.items.iter().enumerate().skip(column.scrolled).take(rows);
        for (row, (index, item)) in shown.enumerate() {
            let area = (left, PADDING + row as f32 * ROW, width, ROW);
            let is_marked = mark == Some(index);
            let (icon, icon_color) =
                if item.is_folder { ("icons/folder.svg", self.folder) } else { ("icons/file.svg", self.file) };
            let (icon_color, name_look) = match (is_marked, line_ground) {
                (true, Some(ground)) => {
                    sheet.fill(area, 0.0, rgb(ground), window);
                    sheet.frame(area, 0.0, 1.0, self.name, window);
                    (self.name, None)
                }
                (true, None) => {
                    sheet.fill(area, 0.0, rgb(self.mark), window);
                    (self.marked.1, Some(self.marked))
                }
                (false, _) => (icon_color, Some((TEXT, self.name))),
            };
            if open == Some(&item.name) {
                sheet.fill((left, area.1, MARK, ROW), 0.0, rgb(self.open), window);
            }
            sheet.icon(icon, (icon_x, area.1 + (ROW - ICON) / 2.0, ICON, ICON), icon_color, window, cx);
            if let Some(look) = name_look {
                let name = look.0.cut(&item.label, end - name_x, window, cx);
                sheet.text(&name, (name_x, area.1 + BASELINE), look, window, cx);
            }
        }
        if column.scrolled > 0 {
            sheet.fade((left, PADDING, width, ROW), Edge::Top, self.ground, window);
        }
        if column.scrolled + rows < column.rows.items.len() {
            sheet.fade((left, PADDING + (rows - 1) as f32 * ROW, width, ROW), Edge::Bottom, self.ground, window);
        }
    }
}

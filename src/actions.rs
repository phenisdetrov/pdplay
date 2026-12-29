//! Everything the keyboard can do in the player, who has the keyboard, and which keys do it.

use crate::{
    keys::{Combination, Press},
    line::Edit,
};

/// Who can have the keyboard, one at a time. The first ones go before the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Question,
    Rename,
    Filter,
    Tree,
    Error,
    Pipette,
    Inspector,
    Player,
    /// Not a place, but the actions that also work where keys type.
    Line,
    /// Not a place either, but the actions that also work everywhere else.
    All,
}

impl Place {
    /// Whether keys without an action type there.
    pub fn types(self) -> bool {
        matches!(self, Self::Filter | Self::Rename)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    TreeShow,
    PlayToggle,
    FrameForward,
    FrameBackward,
    Previous,
    Next,
    RepeatToggle,
    SeekForward,
    SeekBackward,
    SeekForwardSecond,
    SeekBackwardSecond,
    SpeedIncrease,
    SpeedDecrease,
    VolumeIncrease,
    VolumeDecrease,
    VolumeReset,
    BackgroundCycle,
    PixelateToggle,
    PipetteShow,
    InspectorShow,
    BitrateGraphToggle,
    PanelToggle,
    SubtitleToggle,
    SubtitleScaleCycle,
    SubtitleGroundCycle,
    SubtitlePlaceReset,
    Quit,
    /// By so many pixels to the right and down.
    PipetteMove(i32, i32),
    PipetteCopy,
    PipetteHide,
    InspectorHide,
    TreeHide,
    TreePrevious,
    TreeNext,
    TreeIn,
    TreeOut,
    TreeOpen,
    FilterShow,
    FilterReset,
    ContentFilterCycle,
    TreeGoTo,
    TreeTrash,
    TreeRename,
    FilterHide,
    RenameApply,
    RenameCancel,
    QuestionYes,
    QuestionNo,
    Line(Edit),
    CopyReport,
    VolumeMute,
    PanelModeCycle,
    ThemeCycle,
}

impl Action {
    /// Whether holding the key does it again and again.
    pub fn repeats(self) -> bool {
        use Action::*;
        let seeks = matches!(self, SeekForward | SeekBackward | SeekForwardSecond | SeekBackwardSecond);
        let sets = matches!(self, SpeedIncrease | SpeedDecrease | VolumeIncrease | VolumeDecrease);
        let moves = matches!(self, FrameForward | FrameBackward | TreePrevious | TreeNext | TreeIn | TreeOut);
        seeks || sets || moves || matches!(self, PipetteMove(..) | Line(_))
    }
}

const ACTIONS: [(&str, Place, Action); 84] = {
    use crate::line::{Direction::*, Step::*};
    use {Action::*, Edit::*};
    [
        ("player.treeShow", Place::Player, TreeShow),
        ("player.playToggle", Place::Player, PlayToggle),
        ("player.frameForward", Place::Player, FrameForward),
        ("player.frameBackward", Place::Player, FrameBackward),
        ("player.previous", Place::Player, Previous),
        ("player.next", Place::Player, Next),
        ("player.repeatToggle", Place::Player, RepeatToggle),
        ("player.seekForward", Place::Player, SeekForward),
        ("player.seekBackward", Place::Player, SeekBackward),
        ("player.seekForwardSecond", Place::Player, SeekForwardSecond),
        ("player.seekBackwardSecond", Place::Player, SeekBackwardSecond),
        ("player.speedIncrease", Place::Player, SpeedIncrease),
        ("player.speedDecrease", Place::Player, SpeedDecrease),
        ("player.volumeIncrease", Place::Player, VolumeIncrease),
        ("player.volumeDecrease", Place::Player, VolumeDecrease),
        ("player.volumeReset", Place::Player, VolumeReset),
        ("player.backgroundCycle", Place::Player, BackgroundCycle),
        ("player.pixelateToggle", Place::Player, PixelateToggle),
        ("player.pipetteShow", Place::Player, PipetteShow),
        ("player.inspectorShow", Place::Player, InspectorShow),
        ("player.bitrateGraphToggle", Place::Player, BitrateGraphToggle),
        ("player.panelToggle", Place::Player, PanelToggle),
        ("player.subtitleToggle", Place::Player, SubtitleToggle),
        ("player.subtitleScaleCycle", Place::Player, SubtitleScaleCycle),
        ("player.subtitleBackgroundColorCycle", Place::Player, SubtitleGroundCycle),
        ("player.subtitlePlaceReset", Place::Player, SubtitlePlaceReset),
        ("player.quit", Place::Player, Quit),
        ("pipette.left", Place::Pipette, PipetteMove(-1, 0)),
        ("pipette.down", Place::Pipette, PipetteMove(0, 1)),
        ("pipette.up", Place::Pipette, PipetteMove(0, -1)),
        ("pipette.right", Place::Pipette, PipetteMove(1, 0)),
        ("pipette.copy", Place::Pipette, PipetteCopy),
        ("pipette.playToggle", Place::Pipette, PlayToggle),
        ("pipette.pipetteHide", Place::Pipette, PipetteHide),
        ("inspector.inspectorHide", Place::Inspector, InspectorHide),
        ("tree.treeHide", Place::Tree, TreeHide),
        ("tree.previous", Place::Tree, TreePrevious),
        ("tree.next", Place::Tree, TreeNext),
        ("tree.in", Place::Tree, TreeIn),
        ("tree.out", Place::Tree, TreeOut),
        ("tree.open", Place::Tree, TreeOpen),
        ("tree.filterShow", Place::Tree, FilterShow),
        ("tree.filterReset", Place::Tree, FilterReset),
        ("tree.contentFilterCycle", Place::Tree, ContentFilterCycle),
        ("tree.goTo", Place::Tree, TreeGoTo),
        ("tree.trash", Place::Tree, TreeTrash),
        ("tree.rename", Place::Tree, TreeRename),
        ("filter.filterHide", Place::Filter, FilterHide),
        ("rename.apply", Place::Rename, RenameApply),
        ("rename.cancel", Place::Rename, RenameCancel),
        ("question.yes", Place::Question, QuestionYes),
        ("question.no", Place::Question, QuestionNo),
        ("line.back", Place::Line, Line(Move(Back, Character))),
        ("line.forward", Place::Line, Line(Move(Forward, Character))),
        ("line.backWord", Place::Line, Line(Move(Back, Word))),
        ("line.forwardWord", Place::Line, Line(Move(Forward, Word))),
        ("line.backBigWord", Place::Line, Line(Move(Back, BigWord))),
        ("line.forwardBigWord", Place::Line, Line(Move(Forward, BigWord))),
        ("line.begin", Place::Line, Line(Move(Back, Everything))),
        ("line.end", Place::Line, Line(Move(Forward, Everything))),
        ("line.selectBack", Place::Line, Line(Select(Back, Character))),
        ("line.selectForward", Place::Line, Line(Select(Forward, Character))),
        ("line.selectBackWord", Place::Line, Line(Select(Back, Word))),
        ("line.selectForwardWord", Place::Line, Line(Select(Forward, Word))),
        ("line.selectBackBigWord", Place::Line, Line(Select(Back, BigWord))),
        ("line.selectForwardBigWord", Place::Line, Line(Select(Forward, BigWord))),
        ("line.selectAll", Place::Line, Line(SelectAll)),
        ("line.deleteBack", Place::Line, Line(Delete(Back, Character))),
        ("line.deleteForward", Place::Line, Line(Delete(Forward, Character))),
        ("line.deleteBackWord", Place::Line, Line(Delete(Back, Word))),
        ("line.deleteForwardWord", Place::Line, Line(Delete(Forward, Word))),
        ("line.deleteBackBigWord", Place::Line, Line(Delete(Back, BigWord))),
        ("line.deleteForwardBigWord", Place::Line, Line(Delete(Forward, BigWord))),
        ("line.copy", Place::Line, Line(Copy)),
        ("line.cut", Place::Line, Line(Cut)),
        ("line.paste", Place::Line, Line(Paste)),
        ("line.undo", Place::Line, Line(Undo)),
        ("line.redo", Place::Line, Line(Redo)),
        ("error.treeShow", Place::Error, TreeShow),
        ("error.copyReport", Place::Error, CopyReport),
        ("all.volumeMute", Place::All, VolumeMute),
        ("all.panelModeCycle", Place::All, PanelModeCycle),
        ("all.themeCycle", Place::All, ThemeCycle),
        ("all.quit", Place::All, Quit),
    ]
};

pub fn find_action(name: &str) -> Result<(Place, Action), String> {
    let found = ACTIONS.into_iter().find(|(known, ..)| *known == name);
    found.map(|(_, place, action)| (place, action)).ok_or_else(|| format!("There is no action {name:?}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub keys: Combination,
    pub place: Place,
    pub action: Action,
}

impl Binding {
    /// The name of the action in the config.
    pub fn name(&self) -> &'static str {
        let is_it = |(_, place, action): &&(&str, Place, Action)| (*place, *action) == (self.place, self.action);
        ACTIONS.iter().find(is_it).map_or("", |(name, ..)| name)
    }

    /// Whether both cannot be there at the same time.
    pub fn is_same_key(&self, other: &Self) -> bool {
        (self.keys, self.place) == (other.keys, other.place)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bindings(pub Vec<Binding>);

impl Bindings {
    /// What a press does for the one that has the keyboard.
    pub fn find(&self, press: &Press, place: Place) -> Option<Binding> {
        let others = if place.types() { Place::Line } else { Place::All };
        let works = |binding: &&Binding| binding.place == place || binding.place == others;
        let bound = self.0.iter().filter(works).filter(|binding| binding.keys.is_of(press));
        bound.max_by_key(|binding| (binding.place == place, binding.keys.sides())).copied()
    }

    /// The first of the keys of an action, as the config writes it.
    pub fn keys_of(&self, action: Action) -> Option<String> {
        self.0.iter().find(|binding| binding.action == action).map(|binding| binding.keys.to_string())
    }
}

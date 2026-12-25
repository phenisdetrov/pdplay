use crate::app::*;
use gpui::MouseButton::Left;
use std::ops::Range;

// Given: a line with words between spaces, `/` and `\`; the cursor moved by each step from many places, also past both
// ends and while something is selected.
// Expected: back it goes to the beginning of the step, forward to its end. From a selection a character goes to the end
// of it on that side, the other steps go from the cursor.
#[test]
fn i__cursor_moves_by_steps() {
    let mut app = App::typing();
    app.assert_line("ab|c", "left a|bc, left |abc, left |abc, right a|bc, right ab|c, right abc|, right abc|");
    app.assert_line(
        "one two/a\\\\b  c.d|",
        "ctrl+left one_two/a\\\\b__|c.d, ctrl+left one_two/a\\\\|b__c.d, \
        ctrl+left one_two/|a\\\\b__c.d, ctrl+left one_|two/a\\\\b__c.d, ctrl+left |one_two/a\\\\b__c.d, \
        ctrl+left |one_two/a\\\\b__c.d, ctrl+right one|_two/a\\\\b__c.d, ctrl+right one_two|/a\\\\b__c.d, \
        ctrl+right one_two/a|\\\\b__c.d, ctrl+right one_two/a\\\\b|__c.d, ctrl+right one_two/a\\\\b__c.d|, \
        ctrl+right one_two/a\\\\b__c.d|",
    );
    app.assert_line(
        "one two/a\\b  c.d|",
        "alt+left one_two/a\\b__|c.d, alt+left one_|two/a\\b__c.d, \
        alt+left |one_two/a\\b__c.d, alt+left |one_two/a\\b__c.d, alt+right one|_two/a\\b__c.d, \
        alt+right one_two/a\\b|__c.d, alt+right one_two/a\\b__c.d|, alt+right one_two/a\\b__c.d|",
    );
    app.assert_line(
        "one tw|o",
        "ctrl+left one_|two, ctrl+q |one_two, ctrl+q |one_two, ctrl+e one_two|, ctrl+e one_two|",
    );
    app.assert_line("/a b/|", "ctrl+left /a_|b/, ctrl+left /|a_b/, ctrl+left |/a_b/, ctrl+right /a|_b/, ctrl+e /a_b/|");
    app.assert_line("one tw|o four", "alt+right one_two|_four, alt+left one_|two_four");

    for (keys, after) in [
        ("left", "one |two three"),
        ("right", "one two| three"),
        ("ctrl+left", "one |two three"),
        ("ctrl+right", "one two three|"),
        ("alt+left", "one |two three"),
        ("alt+right", "one two three|"),
        ("ctrl+q", "|one two three"),
        ("ctrl+e", "one two three|"),
    ] {
        app.assert_line("one [two] three", &format!("{keys} {}", after.replace(' ', "_")));
    }
    app.assert_line("one [two] three<", "ctrl+right one_two|_three");
    app.assert_line("one [two] three<", "ctrl+left |one_two_three");
}

// Given: a line; each action that selects, one after another, in both directions and across where it started.
// Expected: the cursor moves as with the action that only moves it, and what lies between it and where it started is
// selected; at its start nothing is. Moving without selecting leaves nothing selected.
#[test]
fn i__selecting_moves_cursor_too() {
    let mut app = App::typing();
    app.assert_line(
        "ab|cd",
        "shift+left a[b]cd<, shift+left [ab]cd<, shift+left [ab]cd<, shift+right a[b]cd<, \
        shift+right ab|cd, shift+right ab[c]d, shift+right ab[cd], shift+right ab[cd], left ab|cd",
    );
    app.assert_line(
        "a b/c d|",
        "ctrl+shift+left a_b/c_[d]<, ctrl+shift+left a_b/[c_d]<, ctrl+shift+left a_[b/c_d]<, \
        ctrl+shift+right a_b[/c_d]<, ctrl+shift+q [a_b/c_d]<, ctrl+shift+e a_b/c_d|",
    );
    app.assert_line(
        "|a b/c d",
        "ctrl+shift+right [a]_b/c_d, ctrl+shift+right [a_b]/c_d, alt+shift+right [a_b/c]_d, \
        alt+shift+left [a_]b/c_d, alt+shift+left |a_b/c_d, alt+shift+right [a]_b/c_d, right a|_b/c_d",
    );
    app.assert_line(
        "one [two] three",
        "ctrl+shift+left one_|two_three, ctrl+shift+left [one_]two_three<, \
        ctrl+shift+right one[_]two_three<",
    );
    app.assert_line(
        "one [two] three",
        "ctrl+shift+q [one_]two_three<, ctrl+shift+e one_[two_three], \
        ctrl+a [one_two_three], shift+left [one_two_thre]e, ctrl+a [one_two_three], left |one_two_three",
    );
    app.assert_line("ab|", "ctrl+a [ab], right ab|, ctrl+shift+e ab|");
}

// Given: a line; each action that deletes, with and without something selected, also at both ends.
// Expected: what is selected goes whatever the step is; without that, the step does.
#[test]
fn i__deleting_takes_selection_or_step() {
    let mut app = App::typing();
    app.assert_line(
        "ab|cd",
        "backspace a|cd, shift+backspace a|d, backspace |d, backspace |d, shift+backspace |, \
        shift+backspace |, backspace |",
    );
    app.assert_line(
        "a b/c| d/e f",
        "ctrl+backspace a_b/|_d/e_f, ctrl+shift+backspace a_b/|/e_f, \
        ctrl+backspace a_|/e_f, ctrl+shift+backspace a_|_f",
    );
    app.assert_line(
        "a b/c| d/e f",
        "alt+backspace a_|_d/e_f, alt+shift+backspace a_|_f, alt+backspace |_f, \
        alt+shift+backspace |, alt+shift+backspace |, alt+backspace |",
    );
    for keys in ["", "shift+", "ctrl+", "ctrl+shift+", "alt+", "alt+shift+"] {
        for from in ["one t[w]o three", "one t[w]o three<"] {
            app.assert_line(from, &format!("{keys}backspace one_t|o_three"));
        }
    }
}

// Given: a line and a clipboard with a text; copying, cutting, pasting, deleting and selecting, with and without
// something selected.
// Expected: only copying what is selected changes the clipboard. Cutting deletes what is selected.
#[test]
fn i__cutting_leaves_clipboard() {
    let mut app = App::typing();
    app.set_line("a[bc]d");
    app.set_clipboard("old");
    app.assert_steps("ctrl+x a|d, ctrl+x a|d, ctrl+c a|d, ctrl+a [ad], ctrl+backspace |, ctrl+v old|");
    assert_eq!(app.clipboard().as_deref(), Some("old"));
    app.assert_steps("shift+left ol[d]<, ctrl+c ol[d]<, ctrl+x ol|, ctrl+v old|, ctrl+v oldd|");
    assert_eq!(app.clipboard().as_deref(), Some("d"));
}

// Given: what a text field of Chrome 150 did with the same keys: typing, pasting and undoing in many orders.
// Expected: the same. Typing and pasting replace what is selected. Undoing takes back what was typed in one go and
// brings back what was selected; a new change forgets what was undone. Line breaks at the end of what is pasted are
// left out, the others become spaces.
#[test]
fn i__line_changes_as_in_chrome() {
    let mut app = App::typing();
    let undo = |app: &mut App, steps: &str| {
        app.keys("escape lshift+f f");
        app.assert_steps(steps);
    };
    undo(
        &mut app,
        "a a|, b ab|, space ab_|, c ab_c|, backspace ab_|, backspace ab|, x abx|, ctrl+z ab_c|, ctrl+z |, \
        ctrl+z |, ctrl+shift+z ab_c|, ctrl+shift+z abx|, ctrl+shift+z abx|",
    );
    undo(&mut app, "a a|, b ab|, left a|b, right ab|, c abc|, d abcd|, ctrl+z ab|, ctrl+z |");
    undo(&mut app, "a a|, right a|, b ab|, ctrl+z |");
    undo(&mut app, "a a|, b ab|, left a|b, x ax|b, ctrl+z a|b, y ay|b, ctrl+shift+z ay|b, ctrl+z a|b, ctrl+z |");
    undo(&mut app, "a a|, b ab|, shift+left a[b]<, c ac|, d acd|, ctrl+z a[b]<, ctrl+z |");
    undo(&mut app, "a a|, b ab|, ctrl+z |, c c|, d cd|, ctrl+z |, ctrl+shift+z cd|, e cde|, ctrl+z cd|, ctrl+z |");
    undo(&mut app, "a a|, b ab|, space ab_|, c ab_c|, ctrl+backspace ab_|, x ab_x|, ctrl+z ab_c|, ctrl+z |");

    app.assert_line("[hello] world", "x x|_world, y xy|_world, ctrl+z [hello]_world, ctrl+shift+z xy|_world");
    app.assert_line(
        "hel[lo] world",
        "backspace hel|_world, backspace he|_world, ctrl+z hel[lo]_world, \
        ctrl+shift+z he|_world",
    );
    app.assert_line(
        "hel|lo world",
        "shift+backspace hel|o_world, shift+backspace hel|_world, a hela|_world, \
        shift+backspace hela|world, ctrl+z hel|lo_world",
    );
    app.assert_line(
        "hello| world",
        "shift+backspace hello|world, backspace hell|world, backspace hel|world, \
        ctrl+z hello|world, ctrl+z hello|_world",
    );
    app.assert_line("ab[cd]ef", "x abx|ef, backspace ab|ef, backspace a|ef, ctrl+z abx|ef, ctrl+z ab[cd]ef");
    app.assert_line(
        "one two three|",
        "ctrl+backspace one_two_|, ctrl+backspace one_|, ctrl+z one_two_|, \
        ctrl+z one_two_three|, ctrl+shift+z one_two_|, ctrl+shift+z one_|",
    );
    app.assert_line("one two| three", "ctrl+backspace one_|_three, shift+backspace one_|three, ctrl+z one_two|_three");
    app.assert_line("ab[cd]ef", "ctrl+backspace ab|ef, backspace a|ef, ctrl+z ab|ef, ctrl+z ab[cd]ef");
    app.assert_line("ab[cd]ef", "ctrl+x ab|ef, x abx|ef, y abxy|ef, ctrl+z ab|ef, ctrl+z ab[cd]ef");
    app.assert_line(
        "one [two] three",
        "x one_x|_three, ctrl+q |one_x_three, ctrl+z one_[two]_three, \
        ctrl+shift+z one_x|_three",
    );
    app.assert_line("one t[wo] three<", "x one_tx|_three, ctrl+z one_t[wo]_three<, shift+left one_[two]_three<");
    app.assert_line("|abc", "backspace |abc, x x|abc, backspace |abc, backspace |abc, ctrl+z x|abc, ctrl+z |abc");

    for (pasted, after) in [("X\r\nY\nZ\rT\n\r\n\n", "aX Y Z T|d"), ("\n\n", "a|d"), ("\n  b", "a   b|d")] {
        app.set_line("a[bc]d");
        app.set_clipboard(pasted);
        app.key("lctrl+v");
        assert_eq!(app.line(), after, "{pasted:?}");
        app.key("lctrl+z");
        assert_eq!(app.line(), "a[bc]d", "{pasted:?}");
    }
    app.set_clipboard("P");
    undo(&mut app, "x x|, ctrl+v xP|, y xPy|, ctrl+z xP|, ctrl+z x|, ctrl+z |, ctrl+shift+z x|, ctrl+shift+z xP|");
}

// Given: a line with characters of several signs: a letter with a combining mark, a family, two flags, a thumb with a
// skin color, Hangul from its parts.
// Expected: the cursor passes each at once, selects it and deletes it whole, and a click never puts it inside of one.
#[test]
fn i__characters_stay_whole() {
    const CHARACTERS: [&str; 7] =
        ["a", "e\u{301}", "👨\u{200d}👩\u{200d}👧", "🇫🇷", "🇩🇪", "👍🏽", "\u{1112}\u{1161}\u{11ab}"];
    let mut app = App::typing();
    let text = CHARACTERS.concat();
    app.set_line(&format!("{text}|"));
    for count in (0..CHARACTERS.len()).rev() {
        app.key("left");
        assert_eq!(app.line(), format!("{}|{}", CHARACTERS[..count].concat(), CHARACTERS[count..].concat()));
    }
    for count in 1..=CHARACTERS.len() {
        app.key("lshift+right");
        assert_eq!(app.line(), format!("[{}]{}", CHARACTERS[..count].concat(), CHARACTERS[count..].concat()));
    }
    for x in 560..800 {
        app.click((x as f32, 577.0));
        let before = app.line().split_once('|').unwrap().0.to_owned();
        assert!((0..=CHARACTERS.len()).any(|count| CHARACTERS[..count].concat() == before), "{before}");
    }
    app.key("lctrl+q");
    app.key("lshift+backspace");
    app.key("lshift+backspace");
    assert_eq!(app.line(), format!("|{}", CHARACTERS[2..].concat()));
    app.key("lctrl+e");
    for count in (2..CHARACTERS.len()).rev() {
        app.key("backspace");
        assert_eq!(app.line(), format!("{}|", CHARACTERS[2..count].concat()));
    }
}

/// The middle of the row of the filter so many characters after the start of its line.
fn at(place: f32) -> (f32, f32) {
    (564.0 + place * 9.272, 577.0)
}

// Given: what a text field of Chrome 150 did with the same clicks and drags, big words apart; quick clicks, clicks with
// shift, drags past the ends of the line; the mouse over the line and beside it.
// Expected: a click puts the cursor between the nearest characters, a drag selects by characters, after a double click
// by big words, a triple click selects everything. A click with shift selects up to it. The cursor of the mouse is that
// for text over the line only.
#[test]
fn i__mouse_puts_cursor_and_selects() {
    let mut app = App::typing();
    for (x, y, is_for_text) in
        [(530.0, 560.0, true), (1015.0, 600.0, true), (800.0, 545.0, false), (400.0, 577.0, false)]
    {
        app.move_to((x, y));
        assert_eq!(app.cursor(), if is_for_text { "IBeam" } else { "Arrow" }, "{x} {y}");
    }
    app.set_line("one two  th/ree|");
    let click = |app: &mut App, place: f32, times: usize, expected: &str| {
        app.click_times(at(place), times);
        assert_eq!(app.line(), expected, "{place} {times}");
    };
    click(&mut app, 0.4, 1, "|one two  th/ree");
    click(&mut app, 0.6, 1, "o|ne two  th/ree");
    click(&mut app, 5.4, 1, "one t|wo  th/ree");
    click(&mut app, 30.0, 1, "one two  th/ree|");
    click(&mut app, -1.5, 1, "|one two  th/ree");
    for (place, expected) in [
        (5.5, "one [two]  th/ree"),
        (4.1, "one [two]  th/ree"),
        (6.9, "one [two]  th/ree"),
        (3.2, "one[ ]two  th/ree"),
        (7.8, "one two[  ]th/ree"),
        (9.1, "one two  [th/ree]"),
        (13.5, "one two  [th/ree]"),
        (30.0, "one two  [th/ree]"),
    ] {
        click(&mut app, place, 2, expected);
    }
    for times in 3..6 {
        click(&mut app, 5.5, times, "[one two  th/ree]");
    }
    app.assert_steps("shift+left [one_two__th/re]e");

    app.set_line("one two three four|");
    let drag = |app: &mut App, from: f32, times: usize, moves: &[(f32, &str)]| {
        app.move_to(at(from));
        for count in 1..times {
            app.press_at_once(Left, count, false);
            app.release(Left);
        }
        app.press_at_once(Left, times, false);
        for (place, expected) in moves {
            // Above and below the line too.
            for y in [577.0, 300.0, 700.0] {
                app.move_to((at(*place).0, y));
                assert_eq!(app.line(), *expected, "{place}");
            }
        }
        app.release(Left);
        app.move_to(at(1.0));
        assert_eq!(app.line(), moves[moves.len() - 1].1);
    };
    drag(
        &mut app,
        5.4,
        1,
        &[(9.6, "one t[wo th]ree four"), (5.4, "one t|wo three four"), (2.4, "on[e t]wo three four<")],
    );
    app.assert_steps("shift+left o[ne_t]wo_three_four<");
    drag(&mut app, 2.0, 1, &[(60.0, "on[e two three four]"), (-20.0, "[on]e two three four<")]);
    let words = [(9.2, "one [two three] four"), (1.2, "[one two] three four<"), (20.0, "one [two three four]")];
    drag(&mut app, 5.5, 2, &words);
    drag(&mut app, 5.5, 3, &[(9.2, "[one two three four]")]);

    // The button was released where the window does not see it.
    app.move_to(at(2.0));
    app.press(Left);
    app.leave_window(true);
    app.move_to(at(5.0));
    app.wait(0.2);
    assert_eq!(app.line(), "on|e two three four");

    let click_with_shift = |app: &mut App, place: f32, expected: &str| {
        app.move_to(at(place));
        app.press_at_once(Left, 1, true);
        app.release(Left);
        assert_eq!(app.line(), expected, "{place}");
    };
    click(&mut app, 4.0, 1, "one |two three four");
    click_with_shift(&mut app, 9.0, "one [two t]hree four");
    click_with_shift(&mut app, 2.0, "on[e ]two three four<");
    app.assert_steps("shift+left o[ne_]two_three_four<");
    click(&mut app, 5.5, 2, "one [two] three four");
    click_with_shift(&mut app, 9.4, "one [two three] four");
    click_with_shift(&mut app, 2.0, "[one two] three four<");
}

/// Where the line may paint its caret.
const PLACE: Range<u32> = 561..1011;

/// Where the caret is: the only thing as high as 18 and 2 wide. Nothing is painted outside of the line.
#[track_caller]
fn caret(app: &mut App) -> u32 {
    let shot = app.shot();
    let is_light = |x: &u32| (569..587).all(|y| shot.at((*x as f32, y as f32)) == TEXT);
    let found: Vec<u32> = (558..1040).filter(is_light).collect();
    assert!((1..=3).contains(&found.len()), "{found:?}");
    // The icon is between the two.
    for x in [525.0..536.0, 556.0..561.0, 1011.0..1019.0] {
        assert!(!shot.has_drawing((x, 570.0..590.0), BACKGROUND));
    }
    found[0]
}

// Given: a line several times longer than its place, with the cursor moved from one end to the other and back, by keys
// and by a drag that stays beyond the edge.
// Expected: the caret is always seen inside the place of the line, the text next to it moves only when it has to, and
// nothing is painted outside of that place. When keys do not type, the beginning is seen.
#[test]
fn i__long_line_scrolls_with_cursor() {
    let mut app = App::typing();
    let text = "abcdefghij".repeat(15);
    app.set_clipboard(&text);
    app.key("lctrl+v");
    let end = caret(&mut app);
    assert!((1004..1011).contains(&end), "{end}");
    app.keys("k backspace backspace");
    assert_eq!(caret(&mut app), end);
    app.key("j");
    let at_end = app.shot();
    app.key("left");
    assert!(app.shot().is_same(&at_end, (564.0..980.0, 560.0..595.0)));
    for _ in 0..149 {
        assert!(PLACE.contains(&caret(&mut app)));
        app.key("left");
    }
    let start = caret(&mut app);
    assert!((561..566).contains(&start), "{start}");
    app.key("lctrl+e");
    assert!(app.shot().is_same(&at_end, (545.0..1019.0, 560.0..595.0)));
    app.key("escape");
    let idle = app.shot();
    app.keys("f lctrl+q");
    assert!(app.shot().is_same(&idle, (566.0..1019.0, 560.0..595.0)));

    app.move_to((740.0, 577.0));
    app.press(Left);
    let place = app.line().find('|').unwrap();
    assert_eq!(place, 19);
    app.move_to((1030.0, 577.0));
    app.wait(4.0);
    assert_eq!(app.line(), format!("{}[{}]", &text[..place], &text[place..]));
    app.move_to((540.0, 577.0));
    app.wait(4.0);
    let selected = format!("[{}]{}<", &text[..place], &text[place..]);
    assert_eq!(app.line(), selected);
    app.release(Left);
    app.wait(0.2);
    app.key("lctrl+e");
    app.wait(0.2);
    assert_eq!(app.line(), format!("{text}|"));
}

// Given: a line with nothing, a part and everything selected, while keys type and after that.
// Expected: what is selected is on the color of the text and has the color of the background, and there is no caret
// then.
#[test]
fn i__selected_text_has_colors_of_mockup() {
    let mut app = App::typing();
    app.set_line("ab[lll]cd");
    let shot = app.shot();
    let color = |x: f32, y: f32| shot.at((x, y));
    // Right of the edges and between the letters, above and below them.
    let (start, end) = (564.0 + 2.0 * 9.272, 564.0 + 5.0 * 9.272);
    for (x, is_selected) in [(start - 1.5, false), (start + 1.0, true), (end - 1.0, true), (end + 1.5, false)] {
        for y in [569.5, 586.5] {
            assert_eq!(color(x, y), if is_selected { TEXT } else { BACKGROUND }, "{x} {y}");
        }
    }
    assert_eq!((color(start + 1.0, 568.0), color(start + 1.0, 588.0)), (BACKGROUND, BACKGROUND));
    let darkest = (start as u32 + 1..end as u32).map(|x| color(x as f32, 577.0)[0]).min();
    assert!(darkest < Some(0x20), "{darkest:?}");
    for x in (564..start as u32 - 1).chain(end as u32 + 1..602) {
        assert!((565..590).all(|y| color(x as f32, y as f32)[0] >= BACKGROUND[0]), "{x}");
    }
    app.key("escape");
    let idle = app.shot();
    app.key("f");
    assert_eq!(app.line(), "ab[lll]cd");
    app.key("lctrl+e");
    assert!(app.shot().is_same(&idle, (564.0..628.0, 560.0..595.0)));
}

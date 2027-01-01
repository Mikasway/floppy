//! What the buttons do right now, as they are set. A line stays only if pressing its buttons
//! really sends what it says: it is played through [`Gestures`] with the entries in use.

use slot_input::{
    Action, Btn, Chord, Context, Entry, Gestures, Mod, RawEvent, MENU_HOLD_MS, MENU_TAP_MS,
};
use slot_store::{Binding, KidMode, Platform};

use crate::in_game_rows::Can;
use crate::kid::{allowed, KidWhere};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum How {
    Tap,
    Hold,
    Twice,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Press {
    pub chord: Chord,
    pub how: How,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Does {
    Action(Action),
    /// A on the shelf, as Resume on Insert has it.
    Play,
    PlayFromStart,
    /// A game of a collection taken in hand, to change its place.
    MoveGame,
    /// A game at random.
    DrawGame,
    /// A tile of the wall of collections: opened, its page, and the wall again from there.
    OpenCollection,
    CollectionPage,
    BackToWall,
    PreviousLetter,
    NextLetter,
    ChooseCore,
    LockFastForward,
    /// The two shoulders of a Game Boy game.
    Stretch,
    ActualSize,
    /// The two screens of a DS game on one panel.
    SwitchScreens,
    TouchScreen,
    /// What another program answers in the game in front, while slot is off.
    LeavePcGame,
    LeavePspGame,
    // The music player's.
    OpenTape,
    /// The music folder again.
    ReadMusic,
    OpenPlayer,
    TurnOffMusic,
    PlayOrPause,
    PreviousTrack,
    NextTrack,
    BackTenSeconds,
    ForwardTenSeconds,
    Quieter,
    Louder,
    Shuffle,
    Repeat,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub press: Press,
    pub does: Does,
}

pub struct InGame {
    pub platform: Platform,
    pub can: Can,
    pub rewind: bool,
    pub fast_forward: bool,
    pub palette: bool,
    pub colour: bool,
    pub link_menu: bool,
    /// The shoulders that slot takes from the game.
    pub shoulders: Vec<Btn>,
    /// The button that switches the screens of a DS game, and the one that touches.
    pub ds: [Option<Binding>; 2],
}

#[derive(Default)]
pub struct OnShelf {
    /// The game in front, if any.
    pub game: Option<Platform>,
    /// More than one game on this shelf.
    pub several: bool,
    /// The view decides which directions can jump to another letter.
    pub view: slot_store::ShelfView,
    pub other_shelf: bool,
    pub other_collection: bool,
    pub recents: bool,
    pub collection: bool,
    /// The wall of collections is in front, or the shelf was opened from it.
    pub wall: bool,
    pub under_wall: bool,
    /// The game in front has a place to change in a collection of the player's.
    pub moves: bool,
    pub resume_insert: bool,
    /// B is free to draw a game.
    pub draws: bool,
    /// The music player's own buttons, on its shelf.
    pub music: Option<Vec<(Btn, Does)>>,
}

pub enum Here {
    Game(InGame),
    Shelf(OnShelf),
}

/// What comes first on the sheet. An action that is not here goes last, never missing.
const ORDER: [Action; 25] = [
    Action::PreviousShelf,
    Action::NextShelf,
    Action::PreviousCollection,
    Action::NextCollection,
    Action::Favorite,
    Action::ForgetRecent,
    Action::SaveState,
    Action::LoadState,
    Action::Reset,
    Action::RewindStart,
    Action::FfStart,
    Action::FfToggle,
    Action::Screenshot,
    Action::Guide,
    Action::BrightnessDown,
    Action::BrightnessUp,
    Action::BlueLightDown,
    Action::BlueLightUp,
    Action::ColourCorrectionToggle,
    Action::PalettePrev,
    Action::PaletteNext,
    Action::ShaderPrev,
    Action::ShaderNext,
    Action::RepairCard,
    Action::Restart,
];

pub fn buttons_here(entries: &[Entry], here: &Here, kid: Option<KidMode>) -> Vec<Line> {
    let (context, at) = match here {
        Here::Game(_) => (Context::Game, KidWhere::Playing),
        Here::Shelf(s) if s.music.is_some() => (Context::Shelf, KidWhere::Music),
        Here::Shelf(_) => (Context::Shelf, KidWhere::Shelf),
    };
    let set = set_lines(entries, context, here);
    let all = match here {
        Here::Game(game) => [set, game_lines(entries, game, kid)].concat(),
        Here::Shelf(shelf) => {
            let (first, last) = shelf_lines(entries, shelf, kid);
            [first, set, last].concat()
        }
    };
    all.into_iter()
        .filter(|(press, sent, _)| sends(entries, context, *press, *sent))
        .filter_map(|(press, sent, does)| {
            let kept = match kid {
                Some(mode) => allowed(at, mode, sent)?,
                None => sent,
            };
            // A child's MENU takes the game out instead.
            let does = if kept == sent { does } else { Does::Action(kept) };
            Some(Line { press, does })
        })
        .collect()
}

/// The buttons, what the gestures send for them, and what it does.
type Said = (Press, Action, Does);

fn set_lines(entries: &[Entry], context: Context, here: &Here) -> Vec<Said> {
    let mut set: Vec<&Entry> = entries
        .iter()
        .filter(|e| e.contexts.has(context) && works(e.action, here))
        .collect();
    set.sort_by_key(|e| ORDER.iter().position(|a| *a == e.action).unwrap_or(ORDER.len()));
    set.into_iter()
        .map(|e| {
            let how = match e.action {
                Action::FfStart | Action::RewindStart => How::Hold,
                _ => How::Tap,
            };
            let sent = match e.action {
                Action::FfToggle => Action::FfStart,
                action => action,
            };
            (Press { chord: e.chord, how }, sent, Does::Action(e.action))
        })
        .collect()
}

fn works(action: Action, here: &Here) -> bool {
    match here {
        Here::Game(g) => match action {
            Action::SaveState => g.can.save,
            Action::LoadState => g.can.load && !g.can.linked,
            Action::Polaroids => g.can.states && !g.can.linked,
            Action::Guide => g.can.guide && !g.can.linked,
            Action::Reset => !g.can.linked,
            Action::RewindStart => g.rewind,
            Action::FfStart | Action::FfToggle => g.fast_forward,
            Action::PaletteNext | Action::PalettePrev => g.palette,
            Action::ColourCorrectionToggle => g.colour,
            Action::GameMenu => g.link_menu,
            #[cfg(feature = "nds")]
            Action::ShaderNext | Action::ShaderPrev => g.platform != Platform::Nds,
            _ => true,
        },
        Here::Shelf(s) => match action {
            Action::PreviousShelf | Action::NextShelf => s.other_shelf,
            Action::PreviousCollection | Action::NextCollection => s.other_collection,
            Action::Favorite => s.game.is_some(),
            Action::ForgetRecent => s.game.is_some() && s.recents,
            _ => true,
        },
    }
}

fn game_lines(entries: &[Entry], game: &InGame, kid: Option<KidMode>) -> Vec<Said> {
    let here = |action| match action {
        Action::Polaroids => game.can.states && !game.can.linked,
        Action::GameMenu => game.link_menu,
        _ => true,
    };
    let latch = entries
        .iter()
        .filter(|e| e.action == Action::FfStart && e.contexts.has(Context::Game))
        .filter(|_| game.fast_forward)
        .map(|e| (Press { chord: e.chord, how: How::Twice }, Action::FfStart, Does::LockFastForward));
    let menu = [
        (press(Btn::Menu, How::Tap), Action::QuickMenu),
        (press(Btn::Menu, How::Twice), Action::Polaroids),
        (press(Btn::Menu, How::Hold), Action::Eject),
        (
            Press {
                chord: Chord { modifier: Some(Mod::Select), button: Btn::Menu },
                how: How::Tap,
            },
            Action::GameMenu,
        ),
    ];
    let menu = menu
        .into_iter()
        .filter(|(_, action)| here(*action))
        .map(|(press, action)| (press, action, Does::Action(action)));
    let shoulders = [(Btn::L1, Does::Stretch), (Btn::R1, Does::ActualSize)]
        .into_iter()
        .filter(|(b, _)| kid.is_none() && game.shoulders.contains(b))
        .map(|(b, does)| (press(b, How::Tap), Action::GbaDown(b), does));
    let screens = game.ds.into_iter().zip([(How::Tap, Does::SwitchScreens), (How::Hold, Does::TouchScreen)]);
    let screens = screens.filter_map(|(binding, (how, does))| {
        let chord = crate::input::chord(binding?);
        let sent = match chord.modifier {
            Some(Mod::Menu) => Action::MenuChordDown(chord.button),
            _ => Action::GbaDown(chord.button),
        };
        Some((Press { chord, how }, sent, does))
    });
    latch.chain(screens).chain(menu).chain(shoulders).collect()
}

/// Those that come before the ones the player sets, and those that come after.
fn shelf_lines(entries: &[Entry], s: &OnShelf, kid: Option<KidMode>) -> (Vec<Said>, Vec<Said>) {
    let game = s.game.is_some();
    // A PC game comes with its label and its program: nothing to choose for it.
    let ours = game && s.game != Some(Platform::Port);
    let down = |b, how, does| (press(b, how), Action::GbaDown(b), does);
    let first = [
        (game, down(Btn::A, How::Tap, Does::Play)),
        (s.wall, down(Btn::A, How::Tap, Does::OpenCollection)),
        (s.wall, down(Btn::Start, How::Tap, Does::CollectionPage)),
        (s.under_wall, down(Btn::B, How::Tap, Does::BackToWall)),
        (
            game && s.resume_insert && kid.is_none(),
            down(Btn::A, How::Hold, Does::PlayFromStart),
        ),
    ];
    // Held, the button that takes a game off Recents gives a status on the other shelves.
    let status = entries
        .iter()
        .filter(|e| e.action == Action::ForgetRecent && e.chord.modifier.is_none())
        .map(|e| press(e.chord.button, How::Hold))
        .map(|p| (game && !s.recents, (p, Action::ForgetRecentHold, Does::Action(Action::ForgetRecentHold))));
    // Held, the button of the favorites opens the collections.
    let collections = entries
        .iter()
        .filter(|e| e.action == Action::Favorite && e.chord.modifier.is_none())
        .map(|e| press(e.chord.button, How::Hold))
        .map(|p| (game, (p, Action::FavoriteHold, Does::Action(Action::FavoriteHold))));
    let [before, after] = if s.view == slot_store::ShelfView::List { [Btn::Left, Btn::Right] } else { [Btn::Up, Btn::Down] };
    let letters = s.several && s.view != slot_store::ShelfView::Grid;
    let select = |how, action| (press(Btn::Select, how), action, Does::Action(action));
    let last = [
        (ours, select(How::Tap, Action::SelectTap)),
        (game && !s.collection, select(How::Hold, Action::SelectHold)),
        (game && s.moves, (press(Btn::Select, How::Hold), Action::SelectHold, Does::MoveGame)),
        (ours, down(Btn::Start, How::Tap, Does::ChooseCore)),
        (letters, down(before, How::Tap, Does::PreviousLetter)),
        (letters, down(after, How::Tap, Does::NextLetter)),
        (s.several && s.draws, down(Btn::B, How::Hold, Does::DrawGame)),
    ];
    let kept = |all: Vec<(bool, Said)>| all.into_iter().filter(|(on, _)| *on).map(|(_, l)| l).collect::<Vec<_>>();
    let music = s.music.iter().flatten().map(|(b, does)| down(*b, How::Tap, *does));
    (kept(first.into()).into_iter().chain(music).collect(), kept(collections.chain(status).chain(last).collect()))
}

/// How to come back from a game that runs without slot. Those buttons are not slot's: gptokeyb has
/// them in `port.sh`, and PPSSPP in `psp.sh`, whose menu has the way out.
pub fn way_out(platform: Platform) -> Option<Line> {
    let (press, does) = match platform {
        Platform::Port => (
            Press {
                chord: Chord { modifier: Some(Mod::Select), button: Btn::Start },
                how: How::Tap,
            },
            Does::LeavePcGame,
        ),
        Platform::Psp => (press(Btn::Menu, How::Tap), Does::LeavePspGame),
        _ => return None,
    };
    Some(Line { press, does })
}

fn press(button: Btn, how: How) -> Press {
    Press { chord: Chord { modifier: None, button }, how }
}

/// Whether these buttons send `sent`: another one set to them may answer first.
fn sends(entries: &[Entry], context: Context, press: Press, sent: Action) -> bool {
    let mut g = Gestures::new();
    g.set_entries(entries.to_vec());
    g.set_context(context);
    let button = press.chord.button;
    let mut out = Vec::new();
    if let Some(first) = press.chord.modifier {
        let first = match first {
            Mod::Select => Btn::Select,
            Mod::Menu => Btn::Menu,
            Mod::Button(b) => b,
        };
        g.feed(RawEvent::Down(first), 0);
    }
    let mut now = 20;
    out.extend(g.feed(RawEvent::Down(button), now));
    match press.how {
        How::Tap => {
            out.extend(g.feed(RawEvent::Up(button), now + 20));
            out.contains(&sent)
        }
        How::Hold => {
            out.extend(g.tick(now + MENU_HOLD_MS));
            out.contains(&sent)
        }
        How::Twice => {
            out.extend(g.feed(RawEvent::Up(button), now + 20));
            now += MENU_TAP_MS / 2;
            out.extend(g.feed(RawEvent::Down(button), now));
            out.extend(g.feed(RawEvent::Up(button), now + 20));
            // Locked, the speed outlives the button.
            out.last() == Some(&sent)
        }
    }
}

//! What the Ambience page keeps in `slot.state`. As it comes, the menus look and sound as they
//! did before there was such a page.

/// The top of the page's two volumes: the sound as it was recorded.
pub const SOUND_MAX: u8 = 10;

/// The colours of the menus: the chosen row's, and the ground behind the rows.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum MenuColors {
    #[default]
    Original,
    Ocean,
    Forest,
    Ember,
    Plum,
}

impl MenuColors {
    pub const ALL: [MenuColors; 5] = [
        MenuColors::Original,
        MenuColors::Ocean,
        MenuColors::Forest,
        MenuColors::Ember,
        MenuColors::Plum,
    ];

    pub fn key(self) -> &'static str {
        match self {
            MenuColors::Original => "original",
            MenuColors::Ocean => "ocean",
            MenuColors::Forest => "forest",
            MenuColors::Ember => "ember",
            MenuColors::Plum => "plum",
        }
    }

    pub fn parse(value: &str) -> Option<MenuColors> {
        MenuColors::ALL.into_iter().find(|c| c.key() == value)
    }

    pub fn step(self, right: bool) -> MenuColors {
        let n = MenuColors::ALL.len();
        MenuColors::ALL[(self as usize + if right { 1 } else { n - 1 }) % n]
    }
}

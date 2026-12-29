//! The drawers of blocks in the editor: which there are, in the order the editor shows them, and
//! their names. The engine sorts blocks into them, and `zonk-brand` gives each one its colors, so
//! both take the list from here. No other Zonk crate and no I/O, so making the brand's files
//! doesn't build the engine.

/// A drawer of blocks in the editor, in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Drawer {
    /// Blocks that start a stack.
    Events,
    /// Waits, loops and choices.
    Control,
    /// Lights, relays and other things that turn on and off.
    Lights,
    /// Buzzers.
    Sound,
    /// Things that measure.
    Sensors,
    /// Servos.
    Motion,
    /// Screens.
    Screen,
    /// Numbers, text and sums. Its color and icon are called `math`.
    Operators,
    /// True or false.
    Logic,
    /// Variables.
    Variables,
    /// Lists.
    Lists,
    /// Functions.
    Functions,
}

impl Drawer {
    /// Every drawer, in the order the editor shows them.
    pub const ALL: [Self; 12] = [
        Self::Events,
        Self::Control,
        Self::Lights,
        Self::Sound,
        Self::Sensors,
        Self::Motion,
        Self::Screen,
        Self::Operators,
        Self::Logic,
        Self::Variables,
        Self::Lists,
        Self::Functions,
    ];

    /// Its name in module files, the theme and the icon files.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Events => "events",
            Self::Control => "control",
            Self::Lights => "lights",
            Self::Sound => "sound",
            Self::Sensors => "sensors",
            Self::Motion => "motion",
            Self::Screen => "screen",
            Self::Operators => "math",
            Self::Logic => "logic",
            Self::Variables => "variables",
            Self::Lists => "lists",
            Self::Functions => "functions",
        }
    }

    /// The name people see.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Events => "Events",
            Self::Control => "Control",
            Self::Lights => "Lights",
            Self::Sound => "Sound",
            Self::Sensors => "Sensors",
            Self::Motion => "Motion",
            Self::Screen => "Screen",
            Self::Operators => "Operators",
            Self::Logic => "Logic",
            Self::Variables => "Variables",
            Self::Lists => "Lists",
            Self::Functions => "Functions",
        }
    }

    /// Whether module files may put their blocks in it.
    #[must_use]
    pub const fn holds_modules(self) -> bool {
        match self {
            Self::Events
            | Self::Lights
            | Self::Sound
            | Self::Sensors
            | Self::Motion
            | Self::Screen => true,
            Self::Control
            | Self::Operators
            | Self::Logic
            | Self::Variables
            | Self::Lists
            | Self::Functions => false,
        }
    }

    /// Whether it has a block that starts a stack.
    #[must_use]
    pub const fn has_hats(self) -> bool {
        match self {
            Self::Events | Self::Functions => true,
            Self::Control
            | Self::Lights
            | Self::Sound
            | Self::Sensors
            | Self::Motion
            | Self::Screen
            | Self::Operators
            | Self::Logic
            | Self::Variables
            | Self::Lists => false,
        }
    }

    /// The drawer with this name.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|drawer| drawer.id() == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawers_are_found_by_their_ids() {
        for drawer in Drawer::ALL {
            assert_eq!(Drawer::from_id(drawer.id()), Some(drawer));
        }
        assert_eq!(Drawer::from_id("Operators"), None);
        assert_eq!(Drawer::from_id("math"), Some(Drawer::Operators));
        let mut ids: Vec<&str> = Drawer::ALL.map(Drawer::id).to_vec();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), Drawer::ALL.len());
    }

    #[test]
    fn a_title_is_its_id_in_sentence_case_but_operators_are_math() {
        for drawer in Drawer::ALL {
            let title = drawer.title();
            let id = if drawer == Drawer::Operators {
                "operators"
            } else {
                drawer.id()
            };
            assert_eq!(title.to_lowercase(), id, "{drawer:?}");
            assert!(title.starts_with(char::is_uppercase), "{drawer:?}");
        }
        assert_eq!(Drawer::Operators.id(), "math");
    }

    #[test]
    fn modules_go_in_their_own_drawers_and_hats_start_stacks() {
        let holding: Vec<Drawer> = Drawer::ALL
            .into_iter()
            .filter(|drawer| drawer.holds_modules())
            .collect();
        assert_eq!(
            holding,
            [
                Drawer::Events,
                Drawer::Lights,
                Drawer::Sound,
                Drawer::Sensors,
                Drawer::Motion,
                Drawer::Screen
            ]
        );
        let hats: Vec<Drawer> = Drawer::ALL
            .into_iter()
            .filter(|drawer| drawer.has_hats())
            .collect();
        assert_eq!(hats, [Drawer::Events, Drawer::Functions]);
        assert_eq!(Drawer::Operators.title(), "Operators");
    }
}

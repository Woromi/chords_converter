// Add Clone and Debug to all structs
#[derive(Clone, Debug)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub source_website: String,
    pub key: Option<String>,
    pub tempo: Option<String>,
    /// Time signature, as `3/4`.
    pub meter: Option<String>,
    pub language: Option<String>,
    pub tuning: Option<String>,
    /// The fret the capo is on. `Some(0)` is the source saying there is no
    /// capo, which leaves the song without a `cap` key; `None` is the source
    /// saying nothing, which leaves it for a person to fill in.
    pub capo: Option<u8>,
    /// `Label: value` pairs the source provided that have no field of their
    /// own (year, album, writers, ...), kept in the order they were read.
    pub extra: Vec<(String, String)>,
    /// The strumming patterns the source gave, the main one first.
    pub strumming: Vec<Strum>,
    pub parts: Vec<Part>,
}

/// A strumming pattern, as the songbook's `\strum[16]{label}{pattern}`
/// draws it: one character a stroke, `D` down, `U` up, `x` a muted chuck,
/// `-` a stroke the hand makes without touching the strings. The strokes
/// are eighth notes, or sixteenths when `sixteenths` is set.
#[derive(Clone, Debug, PartialEq)]
pub struct Strum {
    /// Which part of the song it is for (`Chorus`), empty for the main
    /// pattern, which the book prints as "Strumming:".
    pub label: String,
    /// Nothing but `D`, `U`, `x` and `-`, as `Strum::read` checks.
    pub pattern: String,
    pub sixteenths: bool,
}

impl Strum {
    /// The pattern out of how the text format writes it: the strokes,
    /// spaces between them allowed, after an optional `[16]`. `None` for
    /// anything else, so a value that is no pattern stays the text it was.
    pub fn read(label: &str, value: &str) -> Option<Strum> {
        let value = value.trim();
        let (sixteenths, strokes) = match value.strip_prefix("[16]") {
            Some(rest) => (true, rest),
            None => (false, value),
        };
        let pattern: String = strokes.chars().filter(|c| !c.is_whitespace()).collect();
        let strokes_only = pattern.chars().all(|c| matches!(c, 'D' | 'U' | 'x' | '-'));
        (!pattern.is_empty() && strokes_only).then(|| Strum {
            label: label.trim().to_string(),
            pattern,
            sixteenths,
        })
    }
}

#[derive(Clone, Debug)]
pub enum PartType {
    Intro,
    Verse,
    PreChorus,
    Chorus,
    Bridge,
    Instrumental,
    Tab,
    Outro,
    Other(String),
}

#[derive(Clone, Debug)]
pub struct Part {
    pub part_type: PartType,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub lyrics: String,
    pub chords: Vec<PlacedChord>,
}

#[derive(Clone, Debug)]
pub struct PlacedChord {
    pub chord: Chord,
    pub position: usize,
}

#[derive(Clone, Debug)]
pub struct Chord {
    pub root: String,
    pub modifier: Option<String>,
    pub bass: Option<String>,
}

/// The mark a sheet puts where the music goes on with no chord under it —
/// "N.C.", for *no chord*. It is carried as a chord of its own, so that it
/// keeps the column it stands in and the line it stands on still reads as a
/// chord line; the printers know to set it as the rest it is rather than to
/// name it.
pub const NO_CHORD: &str = "N.C.";

impl Chord {
    /// The "no chord" mark, whatever spelling it was read in.
    pub fn no_chord() -> Chord {
        Chord {
            root: NO_CHORD.to_string(),
            modifier: None,
            bass: None,
        }
    }

    /// Whether this is that mark rather than a chord to play.
    pub fn is_no_chord(&self) -> bool {
        self.root == NO_CHORD
    }
}

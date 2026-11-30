//! Tier 3: changes to what a song prints, which a person decides on. Each is
//! offered as a proposal: what it does, roughly how many lines it saves, and
//! the bytes it would replace. Nothing here changes a song by itself.
//!
//! Fitting a page has two stages (decided with the user). First the song is
//! made to fit A4 with changes that act on every paper, since a song that
//! overflows A4 overflows A5 too: `\insertchorus*` for a chorus sung again,
//! `\chordsoff` on parts that reprint chords already shown. Once A4 fits,
//! the changes act on small paper only: `\chordsoffonsmallpage`, then
//! `\smalleronsmallpage` as the last resort (CLAUDE.md "Fitting the page").
//!
//! Within a stage, proposals are rated by how readable they leave the song
//! (decided with the user), not by the space they save alone. Best is all
//! the words and all the chords where they are sung. A chorus shortened to
//! its reminder line costs a glance back to the chorus. A part without its
//! chords costs more: the words are read in one place and the chords in
//! another, line after line. Where chords go off matters too: the nearer a
//! part without chords is to the part before it whose chords it repeats,
//! the better (the reader looks back that far), and of two as near, the
//! chords stay towards the beginning. A smaller type costs the whole song,
//! so it comes last.

use super::{PartSpan, Scan, code_of, scan};
use std::ops::Range;

mod chordlines;
mod inside;
mod typos;

/// The paper a change acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// Every paper: A4 and A5 alike.
    AllPapers = 1,
    /// Small paper (A5) only.
    SmallPaper = 2,
}

/// One replacement of bytes in the song.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub span: Range<usize>,
    pub replacement: String,
}

/// A part of the song, by its first line and its bytes from `\begin…` to
/// the end of `\end…`.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub line: usize,
    pub span: Range<usize>,
}

/// A change offered to the user.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    /// Stable for the same text: `<kind>@<line>`.
    pub id: String,
    pub kind: &'static str,
    pub stage: Stage,
    /// The 1-based line it is about.
    pub line: usize,
    pub description: String,
    /// Printed lines it saves, estimated: a chord row counts as a line.
    pub gain_lines: usize,
    /// How readable the song stays, 0–100, higher is better.
    pub score: u8,
    pub edits: Vec<Edit>,
    /// The parts it relies on: where the chords it hides are still shown,
    /// or the chorus a reminder stands for.
    pub sources: Vec<Source>,
    /// The parts whose chord switch it changes, and to what, for checking
    /// that the proposals chosen together still keep chords spread out.
    effects: Vec<(usize, Chords)>,
    /// For joined lines, what it joins. Joining is offered only once the
    /// joined song is typeset and no line came out too wide, which needs
    /// these to tell a line too wide already.
    joins: Option<Joins>,
}

/// What a proposal joining lines joins: the lines (1-based, inclusive) of
/// its parts, whether they are choruses, and the kind in words.
#[derive(Debug, Clone, PartialEq)]
struct Joins {
    parts: Vec<(usize, usize)>,
    choruses: bool,
    name: String,
    /// The papers whose lines it lengthens, to typeset.
    papers: &'static [&'static str],
}

/// The readability a change leaves, before its place is taken into account.
/// Lines joined in pairs keep every word and every chord in its place:
/// nothing is looked up elsewhere.
const JOINED: u8 = 90;
const REMINDER: u8 = 80;
/// Rows played again printed once with `(×n)`: nothing is looked up
/// elsewhere, only counted.
const REPEATED_ROWS: u8 = 85;
const CHORDS_OFF: u8 = 70;
const SMALLER_TYPE: u8 = 20;
/// The strumming patterns hidden on small paper: every word and chord
/// stays, and a pattern is read once, at the top, not part after part,
/// so it costs less than chords hidden in a part, more than a chorus
/// shortened to its reminder, which is still there to glance back at.
const STRUMMING_OFF: u8 = 72;
/// The second voice in parentheses on the main line instead of a row of its
/// own: every word and chord stays, only which words go together is read
/// from the brackets rather than seen.
const SECOND_VOICE_INLINE: u8 = 85;
/// Taken off for each line between a part without chords and the nearest
/// part showing the same ones (decided with the user: what matters is how
/// far the reader looks for the chords). A verse right after the one whose
/// chords it repeats loses nothing; one after a four-line chorus, 8.
const PER_LINE_AWAY: u8 = 2;
/// A part's chords that cannot be found at all: worse than any distance.
const FAR: usize = 1000;
/// A part without chords and no neighbour of its kind with them, down to
/// chords on the first of a kind alone: "poor", below every change that
/// keeps chords spread out, but not a last resort (the user: Space
/// Oddity's third verse without chords, the first alone keeping them, is
/// a poor song, not a desperate one). Only a smaller type is that.
const UNSPREAD: u8 = 35;
/// The lowest a change that keeps chords spread out goes: still above one
/// that does not.
const POOR: u8 = 40;
/// Taken off, at most, for a change on the first part that can take it,
/// less further on, so the words and chords stay towards the beginning.
/// Small enough that the place never changes a grade on its own.
const EARLY: u8 = 5;

impl Proposal {
    /// Whether it corrects the song rather than fitting a page: what
    /// `check` lists, and `shrink` leaves out.
    pub fn is_correction(&self) -> bool {
        matches!(
            self.kind,
            "restructure"
                | "typo"
                | "apostrophes"
                | "tie"
                | "comma"
                | "chordlines"
                | "quotes"
                | "chordsigns"
        )
    }

    /// What a program groups it under: `fit`, `restructure` or `typo`.
    pub fn category(&self) -> &'static str {
        match self.kind {
            "restructure" => "restructure",
            "typo" | "apostrophes" | "tie" | "comma" | "chordlines" | "quotes" | "chordsigns" => {
                "typo"
            }
            _ => "fit",
        }
    }

    /// Whether it joins lines, and so may be offered only once the joined
    /// song was typeset with no line too wide.
    pub fn needs_width_check(&self) -> bool {
        self.joins.is_some()
    }

    /// The papers to typeset it on before offering it: those whose lines
    /// it makes longer.
    pub fn checked_papers(&self) -> &[&str] {
        self.joins.as_ref().map_or(&[], |j| j.papers)
    }

    /// For joined lines, the kind of part they are joined in, in words.
    pub fn joined_kind(&self) -> Option<&str> {
        self.joins.as_ref().map(|j| j.name.as_str())
    }

    /// Whether a line the typesetter found too wide is one this proposal
    /// would make longer still: a line of a part it joins (a chorus's
    /// line is not known, only that it is in a chorus).
    pub fn lengthens(&self, line: Option<usize>, in_chorus: bool) -> bool {
        let Some(Joins {
            parts, choruses, ..
        }) = &self.joins
        else {
            return false;
        };
        match line {
            Some(line) => parts.iter().any(|&(a, b)| (a..=b).contains(&line)),
            None => in_chorus && *choruses,
        }
    }

    /// The rating in words: what a person reads next to the score.
    pub fn grade(&self) -> &'static str {
        if self.is_correction() {
            return "correction";
        }
        match self.score {
            75.. => "good",
            55.. => "fair",
            35.. => "poor",
            _ => "last resort",
        }
    }
}

/// How much earlier is worse: `EARLY` for the first of `n` places a change
/// could go (the first part of a kind never goes plain, so `k` starts at 1
/// there), nothing for the last.
fn early(k: usize, n: usize) -> u8 {
    if n < 2 {
        return 0;
    }
    // Rounded up, so only the last place goes free.
    (EARLY as usize * (n - 1 - k.min(n - 1))).div_ceil(n - 1) as u8
}

/// Whether a part shows its chords, and on which paper.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Chords {
    Shown,
    /// `\chordsoffonsmallpage`: shown on A4, hidden on A5.
    OffOnSmallPage,
    /// `\chordsoff`: hidden everywhere.
    Off,
}

impl Chords {
    fn plain_on(self, stage: Stage) -> bool {
        match stage {
            Stage::AllPapers => self == Chords::Off,
            Stage::SmallPaper => self != Chords::Shown,
        }
    }
}

/// A switch on a line of its own inside a part, hiding the chords of the
/// lines after it.
#[derive(Debug, Clone)]
struct InsideSwitch {
    /// What it hides them on.
    switch: Chords,
    /// The bytes of its line, line break included.
    line: Range<usize>,
    /// The part's rows with chords before it, which stay shown.
    chorded_before: usize,
}

/// What the generators need to know about one part.
struct PartInfo<'a> {
    part: &'a PartSpan,
    /// The chords of its body, in order; `None` when it replays them (`^`)
    /// or switches chords on and off inside, so they can't be compared.
    /// A part hiding its chords inside where its lines repeat its first
    /// ones (`inside`) still shows them all, so it keeps them.
    chords: Option<Vec<String>>,
    /// How many chords it replays (`^`), when that is all it plays: no
    /// chord of its own and no switch inside.
    carets: Option<usize>,
    /// The chords those `^` play, read from the part of its kind that
    /// memorised them (`replays`), when they are as many as it has.
    replayed: Option<Vec<String>>,
    /// Whether it hides its chords inside, on a line of its own.
    mid_switch: bool,
    /// That switch, when it is the part's one and the lines after it repeat
    /// the chords before it (or have none).
    inside: Option<InsideSwitch>,
    switch: Chords,
    /// Lines it prints, chord rows aside.
    lyric_rows: usize,
    /// Of those, the ones with chords over them.
    chorded_rows: usize,
    /// Its words, chords and macros left out, for comparing lyrics.
    words: String,
    /// The rows of its own `\\plus` lines, with their chord rows: printed
    /// with it, left out of its repeats.
    plus_rows: usize,
}

fn info<'a>(text: &str, part: &'a PartSpan) -> PartInfo<'a> {
    let opening = code_of(&text[part.opening_rest.clone()]);
    let switch = if has_word(opening, "chordsoff") {
        Chords::Off
    } else if has_word(opening, "chordsoffonsmallpage") {
        Chords::OffOnSmallPage
    } else {
        Chords::Shown
    };

    let mut chords = Vec::new();
    let mut replayed = false;
    // Replayed for another reason than its `^` alone.
    let mut tangled = false;
    let mut carets = 0;
    let mut lyric_rows = 0;
    let mut chorded_rows = 0;
    let mut plus_rows = 0;
    let mut words = String::new();
    for line in text[part.body.clone()].lines() {
        let code = code_of(line).trim();
        if code.is_empty() || inside::is_switch(code) {
            continue;
        }
        if has_word(code, "chordsoff")
            || has_word(code, "chordson")
            || has_word(code, "chordsoffonsmallpage")
        {
            replayed = true;
            tangled = true;
        }
        let line_carets = carets_in(code);
        if line_carets > 0 {
            replayed = true;
            carets += line_carets;
        }
        lyric_rows += 1;
        let line_chords = chord_names(code);
        if !line_chords.is_empty() || line_carets > 0 {
            chorded_rows += 1;
        }
        if code.starts_with("\\plus") {
            plus_rows += 1 + usize::from(!line_chords.is_empty());
        }
        chords.extend(line_chords);
        words.push_str(&lyric_words(code));
        words.push('\n');
    }
    // One switch on a line of its own, where the lines after it repeat the
    // chords of those before (or have none): every chord can still be read.
    let (rows, switches) = inside::rows(text, part.body.clone());
    let mid_switch = !switches.is_empty();
    let mut inside = None;
    if let [at] = switches[..] {
        let mut start = part.body.start;
        for raw in text[part.body.clone()].split_inclusive('\n') {
            let code = code_of(raw.trim_end_matches(['\n', '\r'])).trim();
            if inside::is_switch(code) {
                inside = Some(InsideSwitch {
                    switch: if has_word(code, "chordsoff") {
                        Chords::Off
                    } else {
                        Chords::OffOnSmallPage
                    },
                    line: start..start + raw.len(),
                    chorded_before: rows[..at].iter().filter(|r| !r.chords.is_empty()).count(),
                });
                break;
            }
            start += raw.len();
        }
        let conditional = text[part.body.clone()].lines().any(|l| {
            ["\\if", "\\else", "\\fi"]
                .iter()
                .any(|w| code_of(l).contains(w))
        });
        if conditional
            || !(inside::repeats(&rows, at) || rows[at..].iter().all(|r| r.chords.is_empty()))
        {
            replayed = true;
            tangled = true;
        }
    } else if switches.len() > 1 {
        replayed = true;
        tangled = true;
    }
    PartInfo {
        part,
        carets: (carets > 0 && !tangled && chords.is_empty()).then_some(carets),
        replayed: None,
        chords: (!replayed).then_some(chords),
        mid_switch,
        inside: inside.filter(|_| !replayed),
        switch,
        lyric_rows,
        chorded_rows,
        words,
        plus_rows,
    }
}

impl PartInfo<'_> {
    /// The rows that show chords on a paper when the part's own switch is
    /// `state`: none when it hides them there, those before the switch
    /// inside when that one hides the rest there, all of them otherwise.
    /// The chords it plays: those it writes out, or those its `^` replay.
    fn heard(&self) -> Option<&Vec<String>> {
        self.chords.as_ref().or(self.replayed.as_ref())
    }

    fn chorded_shown(&self, state: Chords, paper: Stage) -> usize {
        match &self.inside {
            _ if state.plain_on(paper) => 0,
            Some(inside) if inside.switch.plain_on(paper) => inside.chorded_before,
            _ => self.chorded_rows,
        }
    }
}

/// The chords a line replays: its `^`, an accent (`\^`) aside.
fn carets_in(code: &str) -> usize {
    code.match_indices('^')
        .filter(|(at, _)| !code[..*at].ends_with('\\'))
        .count()
}

/// The parts of the song as the generators see them, the chords their `^`
/// replay read in (`replays`).
fn infos_of<'a>(text: &str, scan: &'a Scan) -> Vec<PartInfo<'a>> {
    let mut infos: Vec<PartInfo> = scan.parts.iter().map(|p| info(text, p)).collect();
    replays(text, &mut infos);
    infos
}

/// The chords each part replaying with `^` plays. Each part type keeps a
/// memory of its own (the package's `songpart/sloka.cfg`; a starred part
/// shares its kind's): the first part of the type with chords memorises
/// them, or a later one saying `\memorize`, and every `^` plays the next
/// of them. A part replaying exactly as many chords as were memorised
/// plays them all, the same as the part they came from, so its chords can
/// be hidden like those of a part that writes them out. One replaying
/// fewer or more plays a progression of its own and is left as it is, and
/// so is one borrowing another type's memory (`\usechords`, `\copychords`,
/// `\replay`), which this does not follow.
fn replays(text: &str, infos: &mut [PartInfo]) {
    let mut memory: std::collections::HashMap<String, Vec<String>> = Default::default();
    for info in infos.iter_mut() {
        let register = info.part.kind.trim_end_matches('*').to_string();
        let opening = code_of(&text[info.part.opening_rest.clone()]);
        let says = |word: &str| {
            has_word(opening, word)
                || text[info.part.body.clone()]
                    .lines()
                    .any(|l| has_word(code_of(l), word))
        };
        if says("usechords") || says("replay") {
            continue;
        }
        if says("copychords") {
            // The later parts of the type replay another type's chords.
            memory.remove(&register);
            continue;
        }
        let memorizes = says("memorize");
        match (&info.chords, info.carets) {
            (Some(chords), _)
                if !chords.is_empty() && (memorizes || !memory.contains_key(&register)) =>
            {
                memory.insert(register, chords.clone());
            }
            (None, Some(n)) => {
                if let Some(memorised) = memory.get(&register)
                    && memorised.len() == n
                {
                    info.replayed = Some(memorised.clone());
                }
            }
            _ => {}
        }
    }
}

/// Whether `code` holds the control word `\word` (and not one it starts).
pub(super) fn has_word(code: &str, word: &str) -> bool {
    let needle = format!("\\{word}");
    code.match_indices(&needle).any(|(at, _)| {
        !code[at + needle.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
    })
}

/// The names of the chords in a line, `\[]` slots and `\[\%]` aside.
pub(super) fn chord_names(code: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = code;
    while let Some(at) = rest.find("\\[") {
        let after = &rest[at + 2..];
        let Some(close) = after.find(']') else { break };
        let name = after[..close].trim();
        if !name.is_empty() && name != "\\%" {
            names.push(name.to_string());
        }
        rest = &after[close + 1..];
    }
    names
}

/// A line's words, lowercased, with chords, macros and punctuation left out.
pub(super) fn lyric_words(code: &str) -> String {
    let mut out = String::new();
    let mut chars = code.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek() {
                Some('[') => {
                    for c in chars.by_ref() {
                        if c == ']' {
                            break;
                        }
                    }
                }
                Some(n) if n.is_alphabetic() => {
                    while chars.peek().is_some_and(|n| n.is_alphabetic()) {
                        chars.next();
                    }
                }
                _ => {
                    chars.next();
                }
            }
            out.push(' ');
        } else if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if matches!(c, '\'' | '’' | '´' | '`') {
            // "I'll" and "Ill" are the same word sung, typed two ways.
        } else {
            out.push(' ');
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every change the song could take, best first: stage by stage, and within
/// a stage by the readability it leaves (`score`), then by the lines it
/// saves, then the later first. A change that saves no line is not offered.
pub fn proposals(text: &str) -> Vec<Proposal> {
    let scan = scan(text);
    let infos = infos_of(text, &scan);

    let mut proposals = Vec::new();
    let names = Names::of(text, &scan);
    proposals.extend(chords_off(&names, &infos, Stage::AllPapers));
    proposals.extend(inside::chords_inside(&names, &infos, Stage::AllPapers));
    proposals.extend(chorus_reminders(text, &scan, &infos, &names));
    proposals.extend(choruses_in_disguise(&infos, &names));
    proposals.extend(repeated_rows(text, &infos, &names));
    proposals.extend(reminders_in_a_row(text, &scan));
    proposals.extend(typos::typos(&infos, &names, scan.lang.as_deref()));
    proposals.extend(chordlines::chords_across_lines(&infos, &names));
    proposals.extend(plus_chords_off(
        text,
        &scan,
        &infos,
        &names,
        Stage::AllPapers,
    ));
    proposals.extend(chords_off(&names, &infos, Stage::SmallPaper));
    proposals.extend(plus_chords_off(
        text,
        &scan,
        &infos,
        &names,
        Stage::SmallPaper,
    ));
    proposals.extend(inside::chords_inside(&names, &infos, Stage::SmallPaper));
    proposals.extend(strumming_off(text, &scan));
    proposals.extend(smaller_type(text, &scan, &infos));
    proposals.extend(second_voice_inline(text, &scan, &infos));
    proposals.extend(joined_lines(&names, &infos, scan.lang.as_deref()).0);

    // Restructuring is worth it even when it saves nothing; a correction a
    // person marked right with `% nocheck` is not one.
    proposals.retain(|p| p.gain_lines > 0 || p.is_correction());
    proposals.retain(|p| !(p.is_correction() && marked_right(text, p)));
    let rank = |p: &Proposal| {
        (
            p.stage,
            std::cmp::Reverse(p.score),
            // The later of two as readable: chords and words stay towards
            // the beginning.
            std::cmp::Reverse(p.line),
            std::cmp::Reverse(p.gain_lines),
        )
    };
    proposals.sort_by_key(rank);
    proposals
}

/// The parts that can take a chord switch: sung parts, not instrumentals.
fn switchable(info: &PartInfo) -> bool {
    !info.part.kind.starts_with("instrumental") && !info.part.conditional
}

/// The chords of a part that repeats an earlier part of its kind, chord for
/// chord, can be hidden: on every paper (`\chordsoff`) or on small paper
/// (`\chordsoffonsmallpage`). The earlier part has to show its chords, and
/// the parts of the kind have to stay spread out: the first shows its
/// chords, and every one without has a neighbour with.
///
/// A plain part reads its chords from the nearest part before it that
/// shows the same ones, so a layout costs the lines between, summed over
/// its plain parts (`layout_cost`, decided with the user). Choosing one
/// change at a time can lead into a corner: in 1 2 R 3 4 R 5 with verse 3
/// plain, hiding 2 sends verse 3 back past the chorus and verse 2. So every
/// layout with one more plain part is weighed as a whole, and when the best
/// one needs chords shown again somewhere, it is offered as one proposal
/// that hides some and shows others (hide 2 and 4, show 3).
fn chords_off(names: &Names, infos: &[PartInfo], stage: Stage) -> Vec<Proposal> {
    let mut kinds: Vec<&str> = infos
        .iter()
        .filter(|i| switchable(i))
        .map(|i| i.part.kind.as_str())
        .collect();
    kinds.sort();
    kinds.dedup();
    kinds
        .into_iter()
        .flat_map(|kind| chords_off_of_kind(names, infos, stage, kind))
        .collect()
}

/// More parts of a kind than this are only offered one change at a time.
const MAX_LAYOUT_PARTS: usize = 16;

fn chords_off_of_kind(
    names: &Names,
    infos: &[PartInfo],
    stage: Stage,
    kind: &str,
) -> Vec<Proposal> {
    let text = names.text;
    let (plain_state, word, id_kind) = match stage {
        Stage::AllPapers => (Chords::Off, "chordsoff", "chordsoff"),
        Stage::SmallPaper => (
            Chords::OffOnSmallPage,
            "chordsoffonsmallpage",
            "chordsoffonsmallpage",
        ),
    };
    let kin: Vec<usize> = (0..infos.len())
        .filter(|&j| infos[j].part.kind == kind && switchable(&infos[j]))
        .collect();
    // The parts whose switch may change: chords to show or hide, and on
    // small paper, not those hidden everywhere already.
    let variable: Vec<usize> = kin
        .iter()
        .copied()
        .filter(|&j| {
            infos[j].heard().is_some_and(|c| !c.is_empty())
                && (!infos[j].mid_switch || infos[j].inside.is_some())
                && (stage == Stage::AllPapers || infos[j].switch != Chords::Off)
        })
        .collect();
    // What a variable part shows when not plain: a part off on small paper
    // only stays so on every paper; one off everywhere gets its chords back.
    let unplain = |j: usize| match (stage, infos[j].switch) {
        (Stage::AllPapers, Chords::OffOnSmallPage) => Chords::OffOnSmallPage,
        _ => Chords::Shown,
    };
    let current: u32 = variable
        .iter()
        .enumerate()
        .filter(|(_, j)| infos[**j].switch.plain_on(stage))
        .fold(0, |m, (b, _)| m | 1 << b);
    let size = current.count_ones() + 1;
    if size as usize > variable.len() {
        return Vec::new();
    }
    let masks: Vec<u32> = if variable.len() <= MAX_LAYOUT_PARTS {
        (0..1u32 << variable.len())
            .filter(|m| m.count_ones() == size)
            .collect()
    } else {
        (0..variable.len())
            .map(|b| current | 1 << b)
            .filter(|m| m.count_ones() == size)
            .collect()
    };

    let state_in = |mask: u32, j: usize| match variable.iter().position(|&v| v == j) {
        Some(b) if mask & 1 << b != 0 => plain_state,
        Some(_) => unplain(j),
        None => infos[j].switch,
    };
    let has_chords = |j: usize| infos[j].heard().is_some_and(|c| !c.is_empty());
    // The chord rows small paper hides: a layout may not hide fewer, or
    // fitting the page would make small paper longer.
    let hidden_small = |mask: u32| -> usize {
        kin.iter()
            .map(|&j| {
                infos[j].chorded_rows - infos[j].chorded_shown(state_in(mask, j), Stage::SmallPaper)
            })
            .sum()
    };

    // How far apart two parts are: the lines printed between them.
    let lines_before = &names.rows_before;
    let end_line = |j: usize| text[..infos[j].part.span.end].matches('\n').count() + 1;
    let gap = |first: usize, second: usize| {
        let from = end_line(first).min(lines_before.len() - 1);
        let to = (infos[second].part.line - 1).min(lines_before.len() - 1);
        lines_before[to].saturating_sub(lines_before[from])
    };
    // Where a plain part's chords are read on a paper: the nearest part of
    // the kind before it with the same chords that shows them there. The
    // reader looks back to chords already played, not ahead.
    let nearest = |mask: u32, j: usize, paper: Stage| {
        kin.iter()
            .copied()
            .filter(|&q| {
                q < j && plays_chords_of(&infos[q], &infos[j]) && !state_in(mask, q).plain_on(paper)
            })
            .min_by_key(|&q| gap(q, j))
    };
    // A layout's cost on each paper: for each part plain there, how far its
    // chords are (decided with the user: the reader looks them up, so the
    // nearer the better).
    let layout_cost = |mask: u32| -> [usize; 2] {
        let mut cost = [0; 2];
        for (p, paper) in [Stage::AllPapers, Stage::SmallPaper]
            .into_iter()
            .enumerate()
        {
            for &j in &kin {
                if has_chords(j) && state_in(mask, j).plain_on(paper) {
                    cost[p] += nearest(mask, j, paper).map_or(FAR, |q| gap(q, j));
                }
            }
        }
        cost
    };
    // A newly plain part repeats chords shown before it.
    let source_before = |mask: u32, j: usize| {
        (0..j).any(|q| {
            infos[q].part.kind == kind
                && plays_chords_of(&infos[q], &infos[j])
                && state_in(mask, q) == Chords::Shown
        })
    };

    struct Layout {
        mask: u32,
        /// On A4 and on A5.
        cost: [usize; 2],
        /// Where the plain parts are, summed: of two layouts as good, the
        /// one with its chords nearer the beginning.
        later: usize,
        /// Per part it changes: the part and its new switch.
        changes: Vec<(usize, Chords)>,
        /// Whether it leaves a part without chords and no neighbour of its
        /// kind with them: allowed, but after every change that does not.
        unspread: bool,
    }
    let small_before = hidden_small(current);
    let mut layouts = Vec::new();
    'mask: for mask in masks {
        let mut changes = Vec::new();
        for &j in &variable {
            let state = state_in(mask, j);
            if state == infos[j].switch {
                continue;
            }
            if state.plain_on(stage) && !source_before(mask, j) {
                continue 'mask;
            }
            changes.push((j, state));
        }
        if hidden_small(mask) < small_before {
            continue;
        }
        let unspread = !spread_out(infos, &changes);
        let later = kin
            .iter()
            .enumerate()
            .filter(|(_, j)| state_in(mask, **j).plain_on(stage))
            .map(|(k, _)| k)
            .sum();
        layouts.push(Layout {
            mask,
            cost: layout_cost(mask),
            later,
            changes,
            unspread,
        });
    }
    let current_cost = layout_cost(current);

    let proposal = |layout: &Layout| -> Proposal {
        let hidden: Vec<usize> = layout
            .changes
            .iter()
            .filter(|c| c.1.plain_on(stage))
            .map(|c| c.0)
            .collect();
        let shown: Vec<(usize, Chords)> = layout
            .changes
            .iter()
            .copied()
            .filter(|c| !c.1.plain_on(stage))
            .collect();
        let line = |j: usize| infos[j].part.line;
        let mut id = format!(
            "{id_kind}@{}",
            hidden
                .iter()
                .map(|&j| line(j).to_string())
                .collect::<Vec<_>>()
                .join("+")
        );
        for (j, _) in &shown {
            id.push_str(&format!("-{}", line(*j)));
        }
        // How much further the reader looks for chords, on the paper where
        // it is further; and of two as near, the later is better.
        let further = (0..2)
            .map(|p| layout.cost[p].saturating_sub(current_cost[p]))
            .max()
            .unwrap();
        let score = if layout.unspread {
            UNSPREAD
        } else {
            (CHORDS_OFF as usize)
                .saturating_sub(PER_LINE_AWAY as usize * further)
                .max(POOR as usize) as u8
        };
        // The chord rows it takes off the paper, less those it brings
        // back: a part hiding its last lines inside already gives only
        // its first ones.
        let shown_on = |j: usize, state: Chords| infos[j].chorded_shown(state, stage);
        let gain = layout
            .changes
            .iter()
            .map(|&(j, to)| shown_on(j, infos[j].switch) as isize - shown_on(j, to) as isize)
            .sum::<isize>()
            .max(0) as usize;
        let mut edits: Vec<Edit> = layout
            .changes
            .iter()
            .map(|&(j, to)| switch_edit(text, infos[j].part, infos[j].switch, to))
            .collect();
        // A switch inside that hides no more than the part's own now does
        // goes: on large paper as well as small, or small alone for both.
        for &(j, to) in &layout.changes {
            if let Some(inside) = &infos[j].inside
                && (to == Chords::Off || to == inside.switch)
            {
                edits.push(Edit {
                    span: inside.line.clone(),
                    replacement: String::new(),
                });
            }
        }
        let mut sources: Vec<usize> = hidden
            .iter()
            .filter_map(|&j| nearest(layout.mask, j, stage))
            .collect();
        sources.sort();
        sources.dedup();
        let description = if shown.is_empty() {
            let j = hidden[0];
            let q = nearest(layout.mask, j, stage).unwrap();
            let away = match gap(q, j) {
                0 => String::new(),
                1 => " (1 line away)".to_string(),
                n => format!(" ({n} lines away)"),
            };
            let stranded = if layout.unspread {
                format!(
                    "; it leaves a {} without chords and none beside it with them",
                    part_name(kind)
                )
            } else {
                String::new()
            };
            format!(
                "{} repeats the chords of {}{away}: \\{word}{stranded}",
                names.parts[j], names.parts[q],
            )
        } else {
            let list = |js: &[usize]| {
                let names: Vec<&str> = js.iter().map(|&j| names.parts[j].as_str()).collect();
                match names.split_last() {
                    Some((last, [])) => last.to_string(),
                    Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
                    None => String::new(),
                }
            };
            let paper = if stage == Stage::AllPapers
                && shown.iter().all(|c| c.1 == Chords::OffOnSmallPage)
            {
                " on large paper"
            } else {
                ""
            };
            let shown: Vec<usize> = shown.iter().map(|c| c.0).collect();
            format!(
                "hide the chords of {} and show them again in {}{paper}, so the {}s without chords are nearer to theirs: \\{word}",
                list(&hidden),
                list(&shown),
                part_name(kind)
            )
        };
        Proposal {
            id,
            kind: id_kind,
            stage,
            line: line(hidden[0]),
            description,
            gain_lines: gain,
            score,
            edits,
            effects: layout.changes.clone(),
            sources: sources.iter().map(|&q| source_of(infos[q].part)).collect(),
            joins: None,
        }
    };

    // Every single change, and the best layout overall when it needs chords
    // shown again and reads better than any single change.
    let singles: Vec<&Layout> = layouts
        .iter()
        .filter(|l| l.mask & current == current)
        .collect();
    let mut proposals: Vec<Proposal> = singles.iter().map(|l| proposal(l)).collect();
    let total = |l: &Layout| l.cost[0] + l.cost[1];
    // Spread out first, then by distance.
    let rank = |l: &Layout| (l.unspread, total(l));
    let best_single = singles.iter().map(|l| rank(l)).min();
    let best = layouts
        .iter()
        .filter(|l| l.mask & current != current)
        .min_by_key(|l| (rank(l), std::cmp::Reverse(l.later)));
    if let Some(best) = best
        && best_single.is_none_or(|c| rank(best) < c)
    {
        proposals.push(proposal(best));
    }
    proposals
}

/// Whether a part plays chords an earlier part shows, so they can be read
/// there: the same chords, "no chord" marks aside (they name nothing to
/// play), or the start of the earlier part's, for a part cut short (a last
/// chorus of three lines). A chord played otherwise is not the same.
fn plays_chords_of(earlier: &PartInfo, part: &PartInfo) -> bool {
    let played = |info: &PartInfo| -> Option<Vec<String>> {
        info.heard().map(|chords| {
            chords
                .iter()
                .filter(|c| c.as_str() != "\\nochord")
                .cloned()
                .collect()
        })
    };
    let (Some(earlier), Some(part)) = (played(earlier), played(part)) else {
        return false;
    };
    !part.is_empty() && (part == earlier || (part.len() >= 2 && earlier.starts_with(&part)))
}

/// The edit that turns a part's chord switch from one state to another.
fn switch_edit(text: &str, part: &PartSpan, from: Chords, to: Chords) -> Edit {
    let opening = &part.opening_rest;
    let word = |c: Chords| match c {
        Chords::Off => "\\chordsoff",
        Chords::OffOnSmallPage => "\\chordsoffonsmallpage",
        Chords::Shown => "",
    };
    let span = match from {
        Chords::Shown => opening.start..opening.start,
        _ => {
            let w = word(from);
            let at = text[opening.clone()]
                .match_indices(w)
                .map(|(at, _)| opening.start + at)
                .find(|&at| {
                    !text[at + w.len()..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphabetic())
                })
                .expect("the switch the part was read with");
            at..at + w.len()
        }
    };
    Edit {
        span,
        replacement: word(to).to_string(),
    }
}

/// A part a proposal relies on, for a program to point at.
fn source_of(part: &PartSpan) -> Source {
    Source {
        line: part.line,
        span: part.span.clone(),
    }
}

/// Whether, with the given parts switched, every kind of part still has its
/// chords spread out on every paper: the first of a kind shows them, and
/// each part without them has a neighbour of its kind with them.
fn spread_out(infos: &[PartInfo], changes: &[(usize, Chords)]) -> bool {
    let changed = |i: usize| {
        changes
            .iter()
            .rev()
            .find(|(at, _)| *at == i)
            .map(|(_, s)| *s)
            .unwrap_or(infos[i].switch)
    };
    let mut kinds: Vec<&str> = infos.iter().map(|i| i.part.kind.as_str()).collect();
    kinds.sort();
    kinds.dedup();
    for paper in [Stage::AllPapers, Stage::SmallPaper] {
        for kind in &kinds {
            let parts: Vec<usize> = (0..infos.len())
                .filter(|&i| infos[i].part.kind == *kind && switchable(&infos[i]))
                .collect();
            // A part written without chords is as plain as one switched off.
            let plain = |switch: &dyn Fn(usize) -> Chords| -> Vec<bool> {
                parts
                    .iter()
                    .map(|&i| {
                        infos[i].chords.as_ref().is_some_and(|c| c.is_empty())
                            || switch(i).plain_on(paper)
                    })
                    .collect()
            };
            // A song may break the rule already; that is not the change's
            // doing. What a change may not do is break it once more, for the
            // part it touches or for a neighbour it leaves stranded.
            let before = violations(&plain(&|i| infos[i].switch));
            let after = violations(&plain(&changed));
            if after > before {
                return false;
            }
        }
    }
    true
}

/// How often a run of parts breaks the spreading rule: a first part
/// without chords, and each part without chords that has no neighbour with
/// them.
fn violations(plain: &[bool]) -> usize {
    let mut count = 0;
    for (k, &is_plain) in plain.iter().enumerate() {
        if !is_plain {
            continue;
        }
        let before = k > 0 && !plain[k - 1];
        let after = k + 1 < plain.len() && !plain[k + 1];
        if k == 0 || !(before || after) {
            count += 1;
        }
    }
    count
}

/// A chorus sung again with the same words as the chorus before it becomes
/// the one-line reminder `\insertchorus*`, when its chords are the same give
/// or take one (`chords_close`): the reminder prints none, so the player
/// plays the chorus before. So does a full `\insertchorus`, and on small
/// paper alone too (`\iflargepaper\insertchorus\else\insertchorus*\fi`):
/// once A4 fits, a chorus shortened to its reminder on A5 reads better than
/// chords hidden in part after part (the user, on Pažitka). A chorus that
/// comes back with new words or other chords keeps them.
fn chorus_reminders(text: &str, scan: &Scan, infos: &[PartInfo], names: &Names) -> Vec<Proposal> {
    let choruses: Vec<usize> = (0..infos.len())
        .filter(|&i| infos[i].part.kind == "chorus")
        .collect();
    // A repeat inside a condition is someone's decision about the papers,
    // which nothing here should second-guess, unless it is the reminder on
    // small paper this offers itself.
    if choruses.iter().any(|&i| infos[i].part.conditional)
        || scan
            .chorus_repeats
            .iter()
            .any(|(span, c)| *c && !small_paper_reminder(text, span))
    {
        return Vec::new();
    }

    // Every place a chorus is sung, typed or reprinted, for preferring the
    // later ones: the chorus is read in full first.
    let mut sung: Vec<usize> = choruses.iter().map(|&i| infos[i].part.line).collect();
    sung.extend(
        scan.chorus_repeats
            .iter()
            .map(|(span, _)| text[..span.start].matches('\n').count() + 1),
    );
    sung.sort();
    let score_at = |line: usize| {
        let k = sung.iter().filter(|&&l| l < line).count();
        REMINDER - early(k, sung.len())
    };

    // The chorus a copy at `at` would be the reminder of: the latest of its
    // number (`\insertchorus*[2]` repeats the latest chorus 2), or for an
    // unnumbered one the latest of all, as a plain `\insertchorus*` does.
    let latest_of = |at: usize, number: Option<u32>| {
        choruses
            .iter()
            .rev()
            .copied()
            .filter(|&i| infos[i].part.span.end <= at)
            .find(|&i| number.is_none() || infos[i].part.number == number)
    };

    let mut proposals = Vec::new();
    for &j in choruses.iter().skip(1) {
        let Some(i) = latest_of(infos[j].part.span.start, infos[j].part.number) else {
            continue;
        };
        let pair = [i, j];
        let (latest, repeat) = (&infos[pair[0]], &infos[pair[1]]);
        // The copy dropped would no longer feed a later chorus that replays
        // its chords.
        let replayed_later = choruses
            .iter()
            .filter(|&&i| i > pair[1])
            .any(|&i| infos[i].chords.is_none());
        // Nor would it be what a full `\insertchorus` after it reprints:
        // that would go back to the chorus before, with that one's chords.
        let next_chorus = choruses
            .iter()
            .find(|&&i| i > pair[1])
            .map_or(text.len(), |&i| infos[i].part.span.start);
        let reprinted_later = scan.chorus_repeats.iter().any(|(span, _)| {
            span.start >= repeat.part.span.end
                && span.start < next_chorus
                && !text[span.clone()].starts_with("\\insertchorus*")
        });
        if latest.part.number != repeat.part.number
            || latest.words != repeat.words
            || latest.words.trim().is_empty()
            || !chords_close(latest, repeat)
            || replayed_later
            || reprinted_later
        {
            continue;
        }
        let star = match repeat.part.number {
            Some(n) => format!("\\insertchorus*[{n}]"),
            None => "\\insertchorus*".to_string(),
        };
        let shown_rows = match repeat.switch {
            Chords::Shown => repeat.chorded_rows,
            _ => 0,
        };
        proposals.push(Proposal {
            id: format!("insertchorus*@{}", repeat.part.line),
            kind: "insertchorus*",
            stage: Stage::AllPapers,
            line: repeat.part.line,
            description: format!(
                "{} has the words of {}: shorten it to {star}",
                names.parts[pair[1]], names.parts[pair[0]]
            ),
            gain_lines: (repeat.lyric_rows + shown_rows).saturating_sub(1),
            score: score_at(repeat.part.line),
            edits: vec![Edit {
                span: repeat.part.span.clone(),
                replacement: star,
            }],
            effects: Vec::new(),
            sources: vec![source_of(latest.part)],
            joins: None,
        });
    }

    // A full reprint becomes the reminder of what it reprints, on every
    // paper or on small paper alone.
    for (r, (span, conditional)) in scan.chorus_repeats.iter().enumerate() {
        let written = &text[span.clone()];
        if written.starts_with("\\insertchorus*") || *conditional {
            continue;
        }
        let Some(latest) = latest_of(span.start, repeat_number(written)).map(|i| &infos[i]) else {
            continue;
        };
        // What the reprint prints: the chorus without its own `\\plus` lines.
        let rows = latest.lyric_rows + latest.chorded_rows - latest.plus_rows;
        let line = text[..span.start].matches('\n').count() + 1;
        proposals.push(Proposal {
            id: format!("insertchorus*@{line}"),
            kind: "insertchorus*",
            stage: Stage::AllPapers,
            line,
            description: format!(
                "{} is reprinted in full: shorten it to \\insertchorus*",
                names.repeats[r]
            ),
            gain_lines: rows.saturating_sub(1),
            score: score_at(line),
            edits: vec![Edit {
                span: span.start..span.start + "\\insertchorus".len(),
                replacement: "\\insertchorus*".to_string(),
            }],
            effects: Vec::new(),
            sources: vec![source_of(latest.part)],
            joins: None,
        });
        // The extra lines sung after it (`\\plus{…}`) go into both branches,
        // after the repeat they belong to.
        let end = plus_lines_end(text, span.end);
        let pluses: Vec<&str> = plus_groups(&text[span.end..end]);
        let starred = written.replacen("\\insertchorus", "\\insertchorus*", 1);
        let replacement = if pluses.is_empty() {
            format!("\\iflargepaper{written}\\else{starred}\\fi")
        } else {
            let lines = |first: &str| {
                std::iter::once(first)
                    .chain(pluses.iter().copied())
                    .map(|l| format!("    {l}\n"))
                    .collect::<String>()
            };
            format!(
                "\\iflargepaper\n{}\\else\n{}\\fi",
                lines(written),
                lines(&starred)
            )
        };
        proposals.push(Proposal {
            id: format!("insertchorus*onsmallpage@{line}"),
            kind: "insertchorus*onsmallpage",
            stage: Stage::SmallPaper,
            line,
            description: format!(
                "{} is reprinted in full: shorten it to \\insertchorus* on small paper",
                names.repeats[r]
            ),
            gain_lines: rows.saturating_sub(1),
            score: score_at(line),
            edits: vec![Edit {
                span: span.start..end,
                replacement,
            }],
            effects: Vec::new(),
            sources: vec![source_of(latest.part)],
            joins: None,
        });
    }
    proposals
}

/// The chords of a `\plus` line hidden where they are those of a line of
/// the chorus reprinted just above it (its last line sung again): on every
/// paper (`\plus{\chordsoff …}`) or on small paper
/// (`\plus{\chordsoffonsmallpage …}`). The chords are a line or two back,
/// as for chords hidden inside a part, and score as those do.
///
/// Only the last `\plus` of a full `\insertchorus`: the package restores the
/// chord state before each line under a reminder, but not under a full
/// reprint, so a switch in one line there would hide the chords of the
/// lines after it too (typeset, package `b592e71`). Under a reminder the
/// chords are not just above, the reminder prints none.
fn plus_chords_off(
    text: &str,
    scan: &Scan,
    infos: &[PartInfo],
    names: &Names,
    stage: Stage,
) -> Vec<Proposal> {
    let (switch, kind) = match stage {
        Stage::AllPapers => ("\\chordsoff", "chordsoffplus"),
        Stage::SmallPaper => ("\\chordsoffonsmallpage", "chordsoffonsmallpageplus"),
    };
    let mut proposals = Vec::new();
    for (r, (span, conditional)) in scan.chorus_repeats.iter().enumerate() {
        let written = &text[span.clone()];
        if *conditional || written.starts_with("\\insertchorus*") {
            continue;
        }
        // The chorus it reprints: the latest of its number, or of all.
        let number = repeat_number(written);
        let Some(chorus) = infos.iter().rev().find(|i| {
            i.part.kind == "chorus"
                && i.part.span.end <= span.start
                && (number.is_none() || i.part.number == number)
        }) else {
            continue;
        };
        if chorus.switch != Chords::Shown || chorus.mid_switch {
            continue;
        }
        let end = plus_lines_end(text, span.end);
        let Some(last) = plus_groups(&text[span.end..end]).last().copied() else {
            continue;
        };
        let content = &last["\\plus{".len()..last.len() - 1];
        if has_word(content, "chordsoff") || has_word(content, "chordsoffonsmallpage") {
            continue;
        }
        let chords = chord_names(content);
        // Which of the chorus's sung lines it plays again, counted from 1.
        let Some(again) = text[chorus.part.body.clone()]
            .lines()
            .map(|line| code_of(line).trim())
            .filter(|code| !code.is_empty() && !inside::is_switch(code))
            .position(|code| chord_names(code) == chords)
            .filter(|_| !chords.is_empty())
        else {
            continue;
        };
        let at = end - last.len() + "\\plus{".len();
        let line = line_at(text, at);
        proposals.push(Proposal {
            id: format!("{kind}@{line}"),
            kind,
            stage,
            line,
            description: format!(
                "the + line after {} plays the chords of the chorus's line {} again: {switch} in it",
                names.repeats[r],
                again + 1
            ),
            gain_lines: 1,
            score: inside::CHORDS_INSIDE,
            edits: vec![Edit {
                span: at..at,
                replacement: format!("{switch} "),
            }],
            effects: Vec::new(),
            sources: vec![source_of(chorus.part)],
            joins: None,
        });
    }
    proposals
}

/// Whether a chorus repeat stands in the reminder on small paper that
/// `chorus_reminders` writes:
/// `\iflargepaper\insertchorus…\else\insertchorus*…\fi`, on one line, or
/// over several with its `\plus` lines.
fn small_paper_reminder(text: &str, span: &Range<usize>) -> bool {
    let Some(open) = text[..span.end].rfind("\\iflargepaper") else {
        return false;
    };
    let Some(close) = text[span.end..].find("\\fi").map(|at| span.end + at + 3) else {
        return false;
    };
    let code: String = text[open..close]
        .lines()
        .map(code_of)
        .collect::<String>()
        .split_whitespace()
        .collect();
    code.starts_with("\\iflargepaper\\insertchorus")
        && code.contains("\\else\\insertchorus*")
        && code.ends_with("\\fi")
        && code.matches("\\iflargepaper").count() == 1
}

/// Where the `\plus{…}` lines after a repeat end: each follows the one
/// before across a line break, but not across a blank line (the package's
/// look-ahead). `at` when there are none.
fn plus_lines_end(text: &str, at: usize) -> usize {
    let mut end = at;
    loop {
        let rest = &text[end..];
        let gap = rest.len() - rest.trim_start().len();
        if rest[..gap].matches('\n').count() > 1 || !rest[gap..].starts_with("\\plus{") {
            return end;
        }
        let Some(len) = group_end(&rest[gap + "\\plus".len()..]) else {
            return end;
        };
        end += gap + "\\plus".len() + len;
    }
}

/// The `\plus{…}` groups in a stretch of text, each as written.
fn plus_groups(text: &str) -> Vec<&str> {
    let mut groups = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("\\plus{") {
        let after = &rest[at + "\\plus".len()..];
        let Some(len) = group_end(after) else { break };
        groups.push(&rest[at..at + "\\plus".len() + len]);
        rest = &after[len..];
    }
    groups
}

/// Every two lines of every part of a kind joined into one (CLAUDE.md
/// "Fitting the page", lever 1): fewer, longer lines, all of the same
/// musical length again, and every word and chord kept. Only when it can be
/// done to every part of the kind alike and nothing between the lines would
/// change its meaning joined. A part of an odd number of lines keeps its
/// last line alone, which is how a verse of two half phrases and a whole one
/// comes out even ("I walk along the river / Down to the old mill / Waiting
/// for the morning train to come"), but only when every part of the kind has that
/// number, so they all come out alike. Whether the joined lines fit the
/// column is for the typesetter to say, so `join` offers it only after
/// measuring (`needs_width_check`).
///
/// Besides the proposals, it says for each kind it could not join why not,
/// so a person is not left to guess whether the lines were too wide.
fn joined_lines(
    names: &Names,
    infos: &[PartInfo],
    lang: Option<&str>,
) -> (Vec<Proposal>, Vec<String>) {
    let text = names.text;
    let mut kinds: Vec<&str> = infos.iter().map(|i| i.part.kind.as_str()).collect();
    kinds.sort();
    kinds.dedup();

    let mut proposals = Vec::new();
    let mut refused = Vec::new();
    let case = typos::capitals(text, infos);
    'kind: for kind in kinds {
        // An instrumental's rows join bar to bar, and a row with its own
        // `\rep` would come to repeat both.
        let bars = kind.starts_with("instrumental");
        let name = if kind == "verse*" {
            "unnumbered verse".to_string()
        } else {
            part_name(kind)
        };
        let mut refuse = |why: String| refused.push(format!("{name}: {why}"));
        let parts: Vec<(usize, &PartInfo)> = infos
            .iter()
            .enumerate()
            .filter(|(_, i)| i.part.kind == kind)
            .collect();

        // Each part's sung lines (byte range, without the newline) and its
        // `% nocheck` lines (whole, with the newline: they go along above
        // the joined line).
        let mut lines_of = Vec::new();
        for &(i, info) in &parts {
            let part = &names.parts[i];
            if info.part.conditional {
                refuse(format!("{part} is printed on one paper only (\\if…)"));
                continue 'kind;
            }
            let body = info.part.body.clone();
            let mut sung: Vec<Range<usize>> = Vec::new();
            let mut marks: Vec<Range<usize>> = Vec::new();
            // Chord switches on a line of their own: the sung lines before
            // each, its whole line, and whether it turns chords on.
            let mut switches: Vec<(usize, Range<usize>, bool)> = Vec::new();
            let mut at = body.start;
            for line in text[body.clone()].split_inclusive('\n') {
                let range = at..at + line.trim_end_matches(['\n', '\r']).len();
                let whole = at..at + line.len();
                at += line.len();
                if is_nocheck_mark(&text[range.clone()]) {
                    marks.push(whole);
                    continue;
                }
                let code = code_of(&text[range.clone()]).trim();
                // A part's own `\\plus` lines are printed only with it,
                // marked +; joined to a line of the part they would print
                // in every repeat.
                if code.starts_with("\\plus") {
                    refuse(format!("{part} ends in \\plus lines"));
                    continue 'kind;
                }
                if inside::is_switch(code) || code == "\\chordson" {
                    switches.push((sung.len(), whole, code == "\\chordson"));
                    continue;
                }
                if text[range.clone()].trim().is_empty() {
                    // Before the first line and after the last, the
                    // layout's own; between lines, a gap that means one.
                    if sung.is_empty() {
                        continue;
                    }
                    if text[at..body.end].trim().is_empty() {
                        break;
                    }
                    refuse(format!(
                        "{part} has an empty line at line {}",
                        line_at(text, range.start)
                    ));
                    continue 'kind;
                }
                sung.push(range);
            }
            if sung.is_empty() {
                refuse(format!("{part} has no lines"));
                continue 'kind;
            }
            lines_of.push((part, sung, marks, switches));
        }

        // A part of one line has nothing to pair and stays as it is (a
        // closing hum), so it does not hold the other parts of its kind to
        // its odd count.
        if lines_of.iter().any(|(_, sung, _, _)| sung.len() > 1) {
            lines_of.retain(|(_, sung, _, _)| sung.len() > 1);
        }
        let mut counts: Vec<usize> = lines_of.iter().map(|(_, sung, _, _)| sung.len()).collect();
        counts.sort();
        counts.dedup();
        let odd = counts.iter().any(|n| n % 2 == 1);
        if odd && counts.len() > 1 {
            let counts: Vec<String> = counts.iter().map(|n| n.to_string()).collect();
            refuse(format!(
                "the parts have {} lines; an odd number pairs only when every part has the same",
                list_words(&counts)
            ));
            continue;
        }
        if counts == [1] {
            refuse(if parts.len() == 1 {
                "one line, nothing to pair".to_string()
            } else {
                "one line each, nothing to pair".to_string()
            });
            continue;
        }
        // The line left alone has to be about as long as a joined pair, or
        // the lines come out unequal after all (a chorus ending in a short
        // hook sung twice). Measured in letters sung, over all the parts.
        if odd && !bars {
            let letters = |r: &Range<usize>| lyric_words(code_of(&text[r.clone()])).chars().count();
            let (mut pairs, mut paired, mut alone) = (0, 0, 0);
            for (_, sung, _, _) in &lines_of {
                let (last, rest) = sung.split_last().expect("not empty");
                alone += letters(last);
                paired += rest.iter().map(letters).sum::<usize>();
                pairs += rest.len() / 2;
            }
            let parts = lines_of.len();
            // alone / parts < 0.6 * paired / pairs, in whole numbers.
            if 10 * alone * pairs < 6 * paired * parts {
                refuse(format!(
                    "the last of its {} lines is much shorter than two joined, so the lines would come out unequal",
                    counts[0]
                ));
                continue;
            }
        }

        let mut edits = Vec::new();
        let mut gain = 0;
        let mut pairs = 0;
        // Lines a comma went after, and lines that may want one.
        let mut commas: Vec<usize> = Vec::new();
        // Line starts made lowercase, and the words of those the song
        // nowhere else writes lowercase.
        let mut lowered = 0;
        let mut unsure_case: Vec<String> = Vec::new();
        let mut unsure: Vec<usize> = Vec::new();
        let mut spans = Vec::new();
        // Switches a joined line would have moved, to say so.
        let mut moved: Vec<String> = Vec::new();
        for (&(_, info), (part, sung, marks, switches)) in parts.iter().zip(&lines_of) {
            // The pairs are joined as if the switches were not there, and
            // each goes back where it was. One that would fall inside a
            // joined line goes to the side that keeps its chords over the
            // whole line (the user): a switch off after it, `\chordson`
            // before it. A switch off after the last pair has nothing left
            // to hide and goes. The join of the pair takes the switch's
            // line out with the space between the two.
            let mut inserts: Vec<(usize, String)> = Vec::new();
            // Where each switch ends up, in sung lines, for the gain.
            let mut placed: Vec<(usize, bool)> = Vec::new();
            for (before, whole, on) in switches {
                let (before, on) = (*before, *on);
                if before % 2 == 0 || before >= sung.len() {
                    placed.push((before, on));
                    continue;
                }
                let switch = text[whole.clone()].trim_end_matches(['\n', '\r']);
                let line = &text[whole.clone()];
                let indent = &line[..line.len() - line.trim_start().len()];
                let word = switch.trim();
                let number = line_at(text, whole.start);
                let to = if on { before - 1 } else { before + 1 };
                if to >= sung.len() {
                    moved.push(format!("{word} at line {number} dropped, nothing after it"));
                    continue;
                }
                moved.push(format!(
                    "{word} at line {number} moved {} the joined line",
                    if on { "before" } else { "after" }
                ));
                inserts.push((sung[to].start, format!("{indent}{word}\n")));
                placed.push((to, on));
            }
            // Whether each sung line shows its chords once joined.
            let shown: Vec<bool> = (0..sung.len())
                .map(|k| {
                    let mut on = info.switch == Chords::Shown;
                    let mut last = 0;
                    for &(at, turn_on) in &placed {
                        if at <= k && at >= last {
                            on = turn_on;
                            last = at;
                        }
                    }
                    on
                })
                .collect();
            for (k, line) in sung.iter().enumerate() {
                let raw = &text[line.clone()];
                let code = code_of(raw);
                let last = k + 1 == sung.len();
                // A line with a line joined after it: the last of an odd
                // number stays alone.
                let joined_after = k % 2 == 0 && !last;
                let number = line_at(text, line.start);
                let why = if code.trim().is_empty() {
                    Some(format!("line {number} of {part} is only a comment"))
                } else if joined_after && code.len() != raw.len() {
                    Some(format!(
                        "line {number} ends in a comment, which would swallow the line joined after it"
                    ))
                } else if let Some(word) =
                    ["textnote", "chordson", "chordsoff", "chordsoffonsmallpage"]
                        .iter()
                        .find(|w| has_word(code, w))
                        .map(|w| format!("\\{w}"))
                        .or_else(|| {
                            ["\\if", "\\else", "\\fi"]
                                .iter()
                                .find(|w| code.contains(**w))
                                .map(|w| format!("{w}…"))
                        })
                {
                    Some(format!(
                        "line {number} holds {word}, which needs a line of its own"
                    ))
                } else if (!last || bars) && has_word(code, "rep") {
                    Some(format!(
                        "line {number} is repeated (\\rep), and joined, its neighbour would be too"
                    ))
                } else {
                    None
                };
                if let Some(why) = why {
                    refuse(why);
                    continue 'kind;
                }
            }
            for pair in sung.chunks(2).filter(|pair| pair.len() == 2) {
                let first = text[pair[0].clone()].trim_end();
                let end = pair[0].start + first.len();
                let next = &text[pair[1].clone()];
                let mut start = pair[1].start + (next.len() - next.trim_start().len());
                // `| a | b |` and `| c | d |` meet at one bar line.
                if bars && first.ends_with('|') && text[start..].starts_with('|') {
                    start += 1;
                    start += text[start..].len() - text[start..].trim_start().len();
                }
                // A comma where the language's rule wants one; where none
                // tells, the place is named for a person to look at.
                if !bars
                    && let Some((edit, word, sure)) =
                        case.lowered(text, pair[0].clone(), pair[1].clone(), lang)
                {
                    edits.push(edit);
                    lowered += 1;
                    if !sure && !unsure_case.contains(&word) {
                        unsure_case.push(word);
                    }
                }
                if !bars && let Some(at) = bare_end(text, pair[0].clone()) {
                    let next_word = lyric_words(code_of(next));
                    let next_word = next_word.split_whitespace().next().unwrap_or("");
                    match typos::comma_before(lang, next_word) {
                        Some(true) => {
                            edits.push(Edit {
                                span: at..at,
                                replacement: ",".to_string(),
                            });
                            commas.push(line_at(text, pair[0].start));
                        }
                        Some(false) => {}
                        None => unsure.push(line_at(text, pair[0].start)),
                    }
                }
                edits.push(Edit {
                    span: end..start,
                    replacement: " ".to_string(),
                });
                // A mark between the two lines goes above them.
                let between: String = marks
                    .iter()
                    .filter(|m| m.start >= end && m.end <= start)
                    .map(|m| text[m.clone()].to_string())
                    .collect();
                let switch: String = inserts
                    .iter()
                    .filter(|(at, _)| *at == pair[0].start)
                    .map(|(_, word)| word.as_str())
                    .collect();
                let between = switch + &between;
                if !between.is_empty() {
                    edits.push(Edit {
                        span: pair[0].start..pair[0].start,
                        replacement: between,
                    });
                }
                let chorded = |r: &Range<usize>| !chord_names(code_of(&text[r.clone()])).is_empty();
                gain += 1;
                // Two chord rows over two lyric rows become one of each; an
                // instrumental's row is its chords alone.
                let k = sung
                    .iter()
                    .position(|r| r == &pair[0])
                    .expect("a sung line");
                if !bars && shown[k] && chorded(&pair[0]) && chorded(&pair[1]) {
                    gain += 1;
                }
                pairs += 1;
            }
            // A switch before the line an odd count leaves alone.
            let pairs_start: Vec<usize> = sung
                .chunks(2)
                .filter(|pair| pair.len() == 2)
                .map(|pair| pair[0].start)
                .collect();
            for (at, word) in inserts {
                if !pairs_start.contains(&at) {
                    edits.push(Edit {
                        span: at..at,
                        replacement: word,
                    });
                }
            }
            let first = text[..info.part.span.start].matches('\n').count() + 1;
            let last = text[..info.part.span.end].matches('\n').count() + 1;
            spans.push((first, last));
        }
        let Some((_, first)) = parts.first() else {
            continue;
        };
        let alone = match counts.as_slice() {
            [n] if n % 2 == 1 => format!(", the last of its {n} lines staying alone"),
            _ => String::new(),
        };
        proposals.push(Proposal {
            id: format!("joinlines@{}", first.part.line),
            kind: "joinlines",
            stage: Stage::AllPapers,
            line: first.part.line,
            description: format!(
                "join every two lines of each {name} into one{alone} ({} lines into {pairs}){}{}{}{}",
                pairs * 2,
                match (lowered, unsure_case.as_slice()) {
                    (0, _) => String::new(),
                    (n, []) => format!("; {n} line start{} made lowercase", if n == 1 { "" } else { "s" }),
                    (n, words) => format!(
                        "; {n} line start{} made lowercase, {} though the song nowhere else writes {} so: check {} a name",
                        if n == 1 { "" } else { "s" },
                        list_words(words),
                        if words.len() == 1 { "it" } else { "them" },
                        if words.len() == 1 { "it is not" } else { "none is" },
                    ),
                },
                match moved.as_slice() {
                    [] => String::new(),
                    moved => format!("; {}", moved.join(", ")),
                },
                match commas.as_slice() {
                    [] => String::new(),
                    lines => format!("; a comma at the end of {}", list_lines(lines)),
                },
                match unsure.as_slice() {
                    [] => String::new(),
                    lines => format!(
                        "; {} may want a comma at {} end",
                        list_lines(lines),
                        if lines.len() == 1 { "its" } else { "their" }
                    ),
                }
            ),
            gain_lines: gain,
            score: JOINED,
            edits,
            effects: Vec::new(),
            sources: Vec::new(),
            joins: Some(Joins {
                parts: spans,
                choruses: kind == "chorus",
                name,
                papers: &["a4", "a5"],
            }),
        });
    }
    (proposals, refused)
}

/// Why no kind of part had lines to join, kind by kind (`join`'s answer
/// when it offers nothing for a kind): the reasons found before typesetting.
pub fn unjoinable(text: &str) -> Vec<String> {
    let scan = scan(text);
    let infos = infos_of(text, &scan);
    let names = Names::of(text, &scan);
    joined_lines(&names, &infos, scan.lang.as_deref()).1
}

/// A part that may be the chorus sung again but typed as something else (a
/// site marked a modulated chorus "key change", and the converter made it
/// an unnumbered verse): the same words as the latest chorus. Only a person
/// can tell, since the same words need not be the same melody, so each such
/// part is its own proposal, and all it does is make the part a chorus,
/// with its own chords (decided with the user). The rest follows from the
/// other rules, one step at a time: `tidy` makes a chorus typed out again
/// `\insertchorus`, and `suggest` offers its reminder. It changes what the
/// parts are, not only how long the song is, so it is a kind of its own,
/// `restructure`, for a program to mark apart.
fn choruses_in_disguise(infos: &[PartInfo], names: &Names) -> Vec<Proposal> {
    let text = names.text;
    let mut proposals = Vec::new();
    let mut latest: Option<usize> = None;
    for (i, info) in infos.iter().enumerate() {
        if info.part.kind == "chorus" {
            latest = Some(i);
            continue;
        }
        let Some(chorus) = latest else { continue };
        if info.part.kind.starts_with("instrumental")
            || info.part.conditional
            || infos[chorus].part.conditional
            || infos[chorus].words.trim().is_empty()
            || info.words != infos[chorus].words
        {
            continue;
        }
        // The opening macro becomes the chorus's, its setup kept, and the
        // closing one with it.
        let bracket = infos[chorus]
            .part
            .number
            .map_or(String::new(), |n| format!("[{n}]"));
        let end = text[..info.part.span.end].rfind("\\end").unwrap();
        proposals.push(Proposal {
            id: format!("restructure@{}", info.part.line),
            kind: "restructure",
            stage: Stage::AllPapers,
            line: info.part.line,
            description: format!(
                "{} has the words of {}: if it is the chorus sung again, make it a chorus",
                names.parts[i], names.parts[chorus]
            ),
            gain_lines: 0,
            score: 0,
            edits: vec![
                Edit {
                    span: info.part.span.start..info.part.opening_rest.start,
                    replacement: format!("\\beginchorus{bracket}"),
                },
                Edit {
                    span: end..info.part.span.end,
                    replacement: "\\endchorus".to_string(),
                },
            ],
            effects: Vec::new(),
            sources: vec![source_of(infos[chorus].part)],
            joins: None,
        });
    }
    proposals
}

/// Whether a chorus sung again plays the chords of the one before, so its
/// reminder, which prints none, leaves nothing out: the same chords, give or
/// take one added, dropped or changed (a site's slip, as in Forever And One).
/// A chorus in another key, or played otherwise, keeps its own (the user).
/// A chorus that replays its chords with `^` plays the same ones.
fn chords_close(latest: &PartInfo, repeat: &PartInfo) -> bool {
    let (Some(a), Some(b)) = (&latest.chords, &repeat.chords) else {
        return true;
    };
    // Edit distance, one row at a time.
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut next = vec![i + 1];
        for (j, y) in b.iter().enumerate() {
            let cost = usize::from(x != y);
            next.push((row[j] + cost).min(row[j + 1] + 1).min(next[j] + 1));
        }
        row = next;
    }
    row[b.len()] <= 1
}

/// An instrumental's row played several times in a row is printed once,
/// with `\rep{n}` at its end (suggested by the user): `| \[Am]\[] | … |`
/// three times becomes `| \[Am]\[] | … | \rep{3}`. A row that already
/// ends with `\rep{k}` counts k times. Rows that replay chords with `^`
/// are left alone: each `^` plays the next chord remembered, so two rows
/// written alike play different chords.
fn repeated_rows(text: &str, infos: &[PartInfo], names: &Names) -> Vec<Proposal> {
    // A row's code without its own `\rep{k}`, and k.
    let counted = |code: &str| -> (String, usize) {
        let code = code.trim();
        if let Some(head) = code.strip_suffix('}')
            && let Some(at) = head.rfind("\\rep{")
            && let Ok(k) = head[at + 5..].trim().parse::<usize>()
        {
            return (head[..at].trim_end().to_string(), k);
        }
        (code.to_string(), 1)
    };
    let mut proposals = Vec::new();
    for (i, info) in infos.iter().enumerate() {
        if !info.part.kind.starts_with("instrumental") || info.part.conditional {
            continue;
        }
        // The rows: byte range of the line (no newline), its code, its count.
        let body = info.part.body.clone();
        let mut rows: Vec<(Range<usize>, String, usize, bool)> = Vec::new();
        let mut at = body.start;
        for raw in text[body.clone()].split_inclusive('\n') {
            let line = raw.trim_end_matches(['\n', '\r']);
            let code = code_of(line);
            let commented = code.len() != line.len();
            if !code.trim().is_empty() {
                let (base, k) = counted(code);
                rows.push((at..at + line.len(), base, k, commented));
            }
            at += raw.len();
        }
        let mut edits = Vec::new();
        let mut gain = 0;
        let mut first_line = None;
        let mut k = 0;
        while k < rows.len() {
            let (span, base, _, commented) = &rows[k];
            let mut end = k + 1;
            while end < rows.len() && rows[end].1 == *base && !rows[end].3 {
                end += 1;
            }
            if end - k > 1 && !commented && !base.contains('^') {
                let total: usize = rows[k..end].iter().map(|r| r.2).sum();
                let line = &text[span.clone()];
                let indent = &line[..line.len() - line.trim_start().len()];
                edits.push(Edit {
                    span: span.start..rows[end - 1].0.end,
                    replacement: format!("{indent}{base} \\rep{{{total}}}"),
                });
                gain += end - k - 1;
                first_line.get_or_insert(text[..span.start].matches('\n').count() + 1);
            }
            k = end;
        }
        let Some(line) = first_line else { continue };
        proposals.push(Proposal {
            id: format!("rep@{line}"),
            kind: "rep",
            stage: Stage::AllPapers,
            line,
            description: format!(
                "{} plays a row again right after itself: print it once with \\rep{{n}}",
                names.parts[i]
            ),
            gain_lines: gain,
            score: REPEATED_ROWS,
            edits,
            effects: Vec::new(),
            sources: Vec::new(),
            joins: None,
        });
    }
    proposals
}

/// The chorus reminder several times in a row is printed once, with
/// `\rep{n}` (the user): `\insertchorus*` twice becomes
/// `\insertchorus* \rep{2}`, the way a reminder sung twice is written.
/// Only the same reminder (number and setup alike) counts, with nothing
/// but empty lines between; one already ending in `\rep{k}` counts k
/// times. A reminder printed on one paper only (`\if…`) stays as it is.
fn reminders_in_a_row(text: &str, scan: &super::Scan) -> Vec<Proposal> {
    // Each reminder alone on its line: the line (no newline), what it
    // reminds of, and how many times.
    let mut alone: Vec<(Range<usize>, &str, usize)> = Vec::new();
    for (span, conditional) in &scan.chorus_repeats {
        let written = &text[span.clone()];
        if *conditional || !written.starts_with("\\insertchorus*") {
            continue;
        }
        let start = text[..span.start].rfind('\n').map_or(0, |i| i + 1);
        let end = text[span.end..]
            .find('\n')
            .map_or(text.len(), |i| span.end + i);
        let line = &text[start..end];
        if !text[start..span.start].trim().is_empty() || code_of(line).len() != line.len() {
            continue;
        }
        let rest = text[span.end..end].trim();
        let times = if rest.is_empty() {
            1
        } else if let Some(k) = rest
            .strip_prefix("\\rep{")
            .and_then(|r| r.strip_suffix('}'))
            .and_then(|k| k.trim().parse::<usize>().ok())
        {
            k
        } else {
            continue;
        };
        alone.push((start..end, written, times));
    }
    let mut proposals = Vec::new();
    let mut k = 0;
    while k < alone.len() {
        let (first, written, _) = &alone[k];
        let mut end = k + 1;
        while end < alone.len()
            && alone[end].1 == *written
            && text[alone[end - 1].0.end..alone[end].0.start]
                .trim()
                .is_empty()
        {
            end += 1;
        }
        if end - k > 1 {
            let total: usize = alone[k..end].iter().map(|r| r.2).sum();
            let line = line_at(text, first.start);
            let indent = {
                let l = &text[first.clone()];
                &l[..l.len() - l.trim_start().len()]
            };
            proposals.push(Proposal {
                id: format!("rep@{line}"),
                kind: "rep",
                stage: Stage::AllPapers,
                line,
                description: format!(
                    "{written} {} times in a row: print it once with \\rep{{{total}}}",
                    end - k
                ),
                gain_lines: end - k - 1,
                score: REPEATED_ROWS,
                edits: vec![Edit {
                    span: first.start..alone[end - 1].0.end,
                    replacement: format!("{indent}{written} \\rep{{{total}}}"),
                }],
                effects: Vec::new(),
                sources: Vec::new(),
                joins: None,
            });
        }
        k = end;
    }
    proposals
}

/// Where a comma would go at the end of a line whose words end bare (no
/// punctuation): right after its last letter, before any chords after it.
fn bare_end(text: &str, line: Range<usize>) -> Option<usize> {
    let mut code = code_of(&text[line.clone()]).trim_end();
    // Chords after the last word, and the spaces between them.
    while code.ends_with(']')
        && let Some(open) = code.rfind("\\[")
    {
        code = code[..open].trim_end();
    }
    let last = code.chars().next_back()?;
    last.is_alphanumeric().then(|| line.start + code.len())
}

fn line_at(text: &str, at: usize) -> usize {
    text[..at].matches('\n').count() + 1
}

/// "line 12", "lines 12 and 30", "lines 12, 30 and 41".
fn list_lines(lines: &[usize]) -> String {
    let words: Vec<String> = lines.iter().map(usize::to_string).collect();
    match words.as_slice() {
        [] => String::new(),
        [one] => format!("line {one}"),
        _ => format!("lines {}", list_words(&words)),
    }
}

/// "3", "3 and 5", "3, 4 and 5".
fn list_words(words: &[String]) -> String {
    match words.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// The kinds of finding about the whole song, not about a line: their mark
/// may stand anywhere in the song.
const SONG_WIDE_KINDS: [&str; 3] = ["apostrophes", "tie", "chordsigns"];

/// The kinds a `% nocheck` line names (`% nocheck comma typo`); empty for a
/// bare `% nocheck`, which stands for every kind. `None` for any other line.
pub(super) fn nocheck_kinds(line: &str) -> Option<Vec<String>> {
    let rest = line.trim().strip_prefix('%')?.trim_start();
    let kinds = rest.strip_prefix("nocheck")?;
    // "nocheckx" is no mark; the kinds follow after blanks.
    if !kinds.is_empty() && !kinds.starts_with([' ', '\t']) {
        return None;
    }
    Some(kinds.split_whitespace().map(str::to_string).collect())
}

/// Whether a person marked a finding right. A mark is a line of its own
/// above the line a finding is about (several marks may stand there, one
/// above the other): `% nocheck <kind> …` confirms the findings of those
/// kinds on that line, a bare `% nocheck` (older songs) all of them. A
/// finding about the whole song (apostrophes, ties) is confirmed by
/// `% nocheck <kind>` anywhere in the song.
fn marked_right(text: &str, p: &Proposal) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    if SONG_WIDE_KINDS.contains(&p.kind) {
        return lines
            .iter()
            .any(|l| nocheck_kinds(l).is_some_and(|kinds| kinds.iter().any(|k| k == p.kind)));
    }
    // The marks right above the finding's line (p.line is 1-based).
    let mut above = p.line.saturating_sub(1);
    while above > 0 {
        above -= 1;
        let Some(kinds) = lines.get(above).and_then(|l| nocheck_kinds(l)) else {
            break;
        };
        if kinds.is_empty() || kinds.iter().any(|k| k == p.kind) {
            return true;
        }
    }
    false
}

/// The edit that marks a finding right, so `check` leaves it out from then
/// on: `% nocheck <kind>` on a line of its own above the line it is about
/// (added to a kinded mark already there), or for a finding about the whole
/// song (apostrophes, ties) before its first part. `None` for a proposal
/// that is no correction.
pub fn dismissal(text: &str, p: &Proposal) -> Option<Edit> {
    if !p.is_correction() {
        return None;
    }
    let line_start = |line: usize| -> usize {
        text.split_inclusive('\n')
            .take(line.saturating_sub(1))
            .map(str::len)
            .sum()
    };
    if SONG_WIDE_KINDS.contains(&p.kind) {
        let first = scan(text).parts.first()?.line;
        return Some(Edit {
            span: line_start(first)..line_start(first),
            replacement: format!("% nocheck {}\n", p.kind),
        });
    }
    // A kinded mark right above: the kind joins it.
    if p.line >= 2 {
        let above_at = line_start(p.line - 1);
        let above = text[above_at..].lines().next().unwrap_or("");
        if let Some(kinds) = nocheck_kinds(above).filter(|k| !k.is_empty()) {
            let indent = &above[..above.len() - above.trim_start().len()];
            return Some(Edit {
                span: above_at..above_at + above.len(),
                replacement: format!("{indent}% nocheck {} {}", kinds.join(" "), p.kind),
            });
        }
    }
    let at = line_start(p.line);
    let line = text[at..].lines().next().unwrap_or("");
    let indent = &line[..line.len() - line.trim_start().len()];
    Some(Edit {
        span: at..at,
        replacement: format!("{indent}% nocheck {}\n", p.kind),
    })
}

/// A line of its own that tells `check` a finding is right (see
/// `marked_right`).
pub(super) fn is_nocheck_mark(line: &str) -> bool {
    nocheck_kinds(line).is_some()
}

/// The last resort on small paper: the whole song a type size smaller
/// (`\smalleronsmallpage`, 8 pt for 9; anything smaller is too small to
/// play from). It goes in front of the first part, where the songbook's
/// songs have it.
fn smaller_type(text: &str, scan: &Scan, infos: &[PartInfo]) -> Vec<Proposal> {
    let already = text
        .lines()
        .map(code_of)
        .any(|code| code.contains("\\smalleronsmallpage"));
    let Some(first) = scan.parts.first() else {
        return Vec::new();
    };
    if already {
        return Vec::new();
    }
    let line_start = text[..first.span.start].rfind('\n').map_or(0, |at| at + 1);
    let rows: usize = infos
        .iter()
        .map(|i| {
            i.lyric_rows
                + if i.switch == Chords::Shown {
                    i.chorded_rows
                } else {
                    0
                }
        })
        .sum();
    vec![Proposal {
        id: format!("smalleronsmallpage@{}", first.line),
        kind: "smalleronsmallpage",
        stage: Stage::SmallPaper,
        line: first.line,
        description: "set the song a size smaller on small paper (8 pt): \\smalleronsmallpage"
            .to_string(),
        // 8 pt for 9 is about one line in nine. It also narrows every line,
        // so it can mend a line too wide on a song too short to save one.
        gain_lines: (rows / 9).max(1),
        score: SMALLER_TYPE,
        edits: vec![Edit {
            span: line_start..line_start,
            replacement: "\\smalleronsmallpage\n\n".to_string(),
        }],
        effects: Vec::new(),
        sources: Vec::new(),
        joins: None,
    }]
}

/// The strumming patterns hidden on small paper
/// (`\\strummingoffonsmallpage`). Small paper prints the `str` block a row
/// a pattern under the capo note, and a `\\strum` in the body as a note
/// of its own. The block is decided at the song's first verse or chorus,
/// so the switch goes in front of the first part, where it hides the
/// notes after it too. Not offered when a switch already turns strumming
/// off; one turning it on is a person's decision, and it stays.
fn strumming_off(text: &str, scan: &Scan) -> Vec<Proposal> {
    let codes: Vec<&str> = text.lines().map(code_of).collect();
    if codes
        .iter()
        .any(|c| has_word(c, "strummingoff") || has_word(c, "strummingoffonsmallpage"))
    {
        return Vec::new();
    }
    let rows = codes
        .iter()
        .map(|c| c.matches("\\strum{").count() + c.matches("\\strum[").count())
        .sum::<usize>();
    let Some(first) = scan.parts.first() else {
        return Vec::new();
    };
    if rows == 0 {
        return Vec::new();
    }
    let line_start = text[..first.span.start].rfind('\n').map_or(0, |at| at + 1);
    vec![Proposal {
        id: format!("strummingoffonsmallpage@{}", first.line),
        kind: "strummingoffonsmallpage",
        stage: Stage::SmallPaper,
        line: first.line,
        description: format!(
            "hide the strumming pattern{} on small paper: \\strummingoffonsmallpage",
            if rows == 1 { "" } else { "s" }
        ),
        gain_lines: rows,
        score: STRUMMING_OFF,
        edits: vec![Edit {
            span: line_start..line_start,
            replacement: "\\strummingoffonsmallpage\n\n".to_string(),
        }],
        effects: Vec::new(),
        sources: Vec::new(),
        joins: None,
    }]
}

/// The second voice inline on large paper: `\\multivoice{main}{second}`
/// printed `main (second)` instead of stacked, which saves the second
/// voice's row on every line that has one. Small paper drops the second
/// voice by default (`a5layout.cfg`), so this is for A4 alone, and A5 must
/// stay as it is: a song that already brings the voice back on A5
/// (`\\multivoiceinlineonsmallpage`) gets `\\multivoiceinline` instead, any
/// other `\\iflargepaper\\multivoiceinline\\fi` (a plain
/// `\\multivoiceinline` would bring it back on A5 too). The lines get
/// longer, so it is offered only once A4 is typeset with it and no line
/// came out too wide (`checked_papers`). Nor is it offered when a second
/// voice sits inside a word (`splits_a_word`): stacked, `count` over `Five`
/// followed by `down` reads as one word, inline it is `count (Five) down`.
fn second_voice_inline(text: &str, scan: &Scan, infos: &[PartInfo]) -> Vec<Proposal> {
    let codes: Vec<&str> = text.lines().map(code_of).collect();
    if codes
        .iter()
        .any(|c| has_word(c, "multivoiceinline") || has_word(c, "multivoiceoff"))
    {
        return Vec::new();
    }
    // The lines with a second voice to print, one by one.
    let mut lines = Vec::new();
    let mut choruses = false;
    for info in infos {
        let body = info.part.body.clone();
        let mut at = body.start;
        for raw in text[body].split_inclusive('\n') {
            let line = line_at(text, at);
            at += raw.len();
            let code = code_of(raw);
            if splits_a_word(code) {
                return Vec::new();
            }
            if second_voices(code) {
                lines.push((line, line));
                choruses |= info.part.kind == "chorus";
            }
        }
    }
    let (Some(first), Some(&(line, _))) = (scan.parts.first(), lines.first()) else {
        return Vec::new();
    };
    // The switch already there, outside comments.
    let mut offset = 0;
    let mut written = None;
    for raw in text.split_inclusive('\n') {
        if let Some(at) = code_of(raw).find("\\multivoiceinlineonsmallpage") {
            written = Some(offset + at);
            break;
        }
        offset += raw.len();
    }
    let edit = match written {
        Some(at) => Edit {
            span: at..at + "\\multivoiceinlineonsmallpage".len(),
            replacement: "\\multivoiceinline".to_string(),
        },
        None => {
            let line_start = text[..first.span.start].rfind('\n').map_or(0, |at| at + 1);
            Edit {
                span: line_start..line_start,
                replacement: "\\iflargepaper\\multivoiceinline\\fi\n\n".to_string(),
            }
        }
    };
    let gain = lines.len();
    vec![Proposal {
        id: format!("multivoiceinline@{line}"),
        kind: "multivoiceinline",
        stage: Stage::AllPapers,
        line,
        description: format!(
            "print the second voice in parentheses on its line on large paper, not under it: {} (A5 as it is)",
            edit.replacement.trim_end()
        ),
        gain_lines: gain,
        score: SECOND_VOICE_INLINE,
        edits: vec![edit],
        effects: Vec::new(),
        sources: Vec::new(),
        joins: Some(Joins {
            parts: lines,
            choruses,
            name: "second voice".to_string(),
            papers: &["a4"],
        }),
    }]
}

/// Whether a line has a `\\multivoice{main}{second}` whose second voice
/// prints something.
fn second_voices(code: &str) -> bool {
    let mut rest = code;
    while let Some(at) = rest.find("\\multivoice{") {
        rest = &rest[at + "\\multivoice".len()..];
        let Some(main) = group_end(rest) else {
            return false;
        };
        rest = &rest[main..];
        if !rest.starts_with('{') {
            continue;
        }
        let Some(second) = group_end(rest) else {
            return false;
        };
        if !rest[1..second - 1].trim().is_empty() {
            return true;
        }
        rest = &rest[second..];
    }
    false
}

/// Whether printing this line's second voices inline would cut a word in
/// two. Inline, `\\multivoice{main}{second}` prints `main (second)` right
/// where it stands, so the parenthesis lands inside a word when a letter
/// follows the group (`{\\multivoice{count}{Five,}}down`), chords and
/// braces aside, since they print nothing on the lyric line. A second
/// voice written in two abutting groups is one word cut the same way
/// (`{\\multivoice{Con}{Li}}{\\multivoice{trol}{ftoff}}`). A group whose
/// second voice is empty prints no parenthesis and cuts nothing.
fn splits_a_word(code: &str) -> bool {
    let mut rest = code;
    while let Some(at) = rest.find("\\multivoice{") {
        rest = &rest[at + "\\multivoice".len()..];
        let Some(main) = group_end(rest) else {
            return false;
        };
        rest = &rest[main..];
        if !rest.starts_with('{') {
            continue;
        }
        let Some(second) = group_end(rest) else {
            return false;
        };
        let voiced = !rest[1..second - 1].trim().is_empty();
        rest = &rest[second..];
        if !voiced {
            continue;
        }
        // What prints next on the lyric line: skip braces and chords.
        let mut next = rest;
        loop {
            if let Some(after) = next.strip_prefix(['{', '}']) {
                next = after;
            } else if let Some(chord) = next.strip_prefix("\\[") {
                match chord.find(']') {
                    Some(end) => next = &chord[end + 1..],
                    None => break,
                }
            } else {
                break;
            }
        }
        if next.starts_with(char::is_alphanumeric) || next.starts_with("\\multivoice{") {
            return true;
        }
    }
    false
}

/// The length of the `{…}` group `text` starts with, braces included.
fn group_end(text: &str) -> Option<usize> {
    let mut depth = 0;
    for (i, c) in text.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ if depth == 0 => return None,
            _ => {}
        }
    }
    None
}

/// What a person calls each part, for the descriptions: "verse 3", as the
/// page prints it, and "the 2nd chorus" for the parts printed without a
/// number. A chorus reprinted with `\insertchorus` counts as sung again.
struct Names<'a> {
    text: &'a str,
    /// One per part of the scan.
    parts: Vec<String>,
    /// One per `\insertchorus…` of the scan.
    repeats: Vec<String>,
    /// Per line of the song, the lines printed before it: a sung line is
    /// one, and a full `\insertchorus` the whole chorus it reprints.
    rows_before: Vec<usize>,
}

impl<'a> Names<'a> {
    fn of(text: &'a str, scan: &Scan) -> Self {
        // Every part and reprint in the order of the song.
        enum At<'p> {
            Part(usize, &'p PartSpan),
            Repeat(usize, Option<u32>),
        }
        let mut all: Vec<(usize, At)> = scan
            .parts
            .iter()
            .enumerate()
            .map(|(i, p)| (p.span.start, At::Part(i, p)))
            .collect();
        for (r, (span, _)) in scan.chorus_repeats.iter().enumerate() {
            all.push((
                span.start,
                At::Repeat(r, repeat_number(&text[span.clone()])),
            ));
        }
        all.sort_by_key(|(at, _)| *at);

        let mut parts = vec![String::new(); scan.parts.len()];
        let mut repeats = vec![String::new(); scan.chorus_repeats.len()];
        let mut seen: Vec<(String, Option<u32>)> = Vec::new();
        let mut verses = 0;
        let mut latest_chorus = None;
        let mut count = |key: (String, Option<u32>)| {
            seen.push(key.clone());
            seen.iter().filter(|k| **k == key).count()
        };
        let chorus = |n: usize, number: Option<u32>| match number {
            Some(number) => format!("the {} chorus R{number}", ordinal(n)),
            None => format!("the {} chorus", ordinal(n)),
        };
        for (_, at) in all {
            match at {
                At::Part(i, p) if p.kind == "verse" => {
                    verses += 1;
                    parts[i] = format!("verse {verses}");
                }
                At::Part(i, p) if p.kind == "chorus" => {
                    latest_chorus = Some(p.number);
                    parts[i] = chorus(count(("chorus".into(), p.number)), p.number);
                }
                At::Part(i, p) => {
                    let name = if p.kind == "verse*" {
                        "unnumbered verse".to_string()
                    } else {
                        part_name(&p.kind)
                    };
                    let n = count((name.clone(), None));
                    parts[i] = format!("the {} {name}", ordinal(n));
                }
                At::Repeat(r, number) => {
                    // `[]` or none: the latest chorus, whichever it was.
                    let number = number.or(latest_chorus.flatten());
                    repeats[r] = chorus(count(("chorus".into(), number)), number);
                }
            }
        }
        // A full reprint prints the latest chorus before it.
        let mut reprint_rows = std::collections::HashMap::new();
        for (span, _) in &scan.chorus_repeats {
            if text[span.clone()].starts_with("\\insertchorus*") {
                continue;
            }
            let latest = scan
                .parts
                .iter()
                .rev()
                .find(|p| p.kind == "chorus" && p.span.end <= span.start);
            if let Some(chorus) = latest {
                let rows = text[chorus.body.clone()]
                    .lines()
                    .filter(|l| !code_of(l).trim().is_empty())
                    .count();
                reprint_rows.insert(text[..span.start].matches('\n').count() + 1, rows);
            }
        }
        let mut rows_before = vec![0usize];
        for (n, line) in text.lines().enumerate() {
            let code = code_of(line).trim();
            let rows = match reprint_rows.get(&(n + 1)) {
                Some(&rows) => rows,
                // A part's opening and closing lines print nothing, nor
                // does a chord switch.
                None => usize::from(
                    !code.is_empty()
                        && !code.starts_with("\\begin")
                        && !code.starts_with("\\end")
                        && !inside::is_switch(code),
                ),
            };
            rows_before.push(rows_before.last().unwrap() + rows);
        }
        Names {
            text,
            parts,
            repeats,
            rows_before,
        }
    }
}

/// The `n` of `\insertchorus[n]` or `\insertchorus*[n]`, if given.
fn repeat_number(written: &str) -> Option<u32> {
    let rest = written.strip_prefix("\\insertchorus")?;
    let rest = rest.strip_prefix('*').unwrap_or(rest).strip_prefix('[')?;
    rest[..rest.find(']')?].trim().parse().ok()
}

fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// A part's kind in words. A kind a song defines for itself
/// (`\newSongPartType{bridgeb}{**}…`) has no name but its macro.
fn part_name(kind: &str) -> String {
    let kind = kind.trim_end_matches('*');
    match kind {
        "verse" | "chorus" | "bridge" | "intro" | "outro" | "interlude" => kind.to_string(),
        "prechorus" => "pre-chorus".to_string(),
        "instrumental" => "instrumental part".to_string(),
        _ => {
            // A song's own variant of a part (`\\newSongPartType{verseB}{B:}`,
            // a second kind of verse) is named as one: "verse B".
            let split = kind
                .char_indices()
                .find(|(_, c)| c.is_ascii_uppercase() || c.is_ascii_digit())
                .map(|(at, _)| at);
            let known = |base: &str| !part_name(base).starts_with('\\');
            match split {
                Some(at) if at > 0 && known(&kind[..at]) => {
                    format!("{} {}", part_name(&kind[..at]), &kind[at..])
                }
                _ => format!("\\begin{kind} part"),
            }
        }
    }
}

/// Applies the chosen proposals together. They must not overlap, and
/// together they must still keep chords spread out.
pub fn apply(text: &str, chosen: &[&Proposal]) -> Result<String, String> {
    let mut edits: Vec<&Edit> = chosen.iter().flat_map(|p| &p.edits).collect();
    edits.sort_by_key(|e| (e.span.start, e.span.end));
    for pair in edits.windows(2) {
        if pair[1].span.start < pair[0].span.end
            || (pair[0].span == pair[1].span && pair[0].span.is_empty())
        {
            return Err(
                "the chosen proposals change the same text; apply one, then ask again".into(),
            );
        }
    }
    // Chords hidden inside a part count its lines as they are: any other
    // change to the part (its switch, its lines joined) is a second look.
    for p in chosen.iter().filter(|p| p.kind.ends_with("inside")) {
        let part = &p.sources[0].span;
        let touches = chosen.iter().any(|q| {
            !std::ptr::eq(*p, *q)
                && q.edits
                    .iter()
                    .any(|e| e.span.start < part.end && part.start <= e.span.start)
        });
        if touches {
            return Err(
                "the chosen proposals change the same part; apply one, then ask again".into(),
            );
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for edit in edits {
        out.push_str(&text[at..edit.span.start]);
        out.push_str(&edit.replacement);
        at = edit.span.end;
    }
    out.push_str(&text[at..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(body: &str) -> String {
        format!("\\beginsong{{T}}[\n    lang={{czech}},\n]\n\n{body}\\endsong\n")
    }

    fn part(head: &str, lines: &[&str]) -> String {
        let kind = head.trim_start_matches("\\begin");
        let kind = kind
            .split(['[', '\\'])
            .next()
            .unwrap()
            .trim_end_matches('*');
        let body: String = lines.iter().map(|l| format!("    {l}\n")).collect();
        format!("{head}\n{body}\\end{kind}\n\n")
    }

    const V: [&str; 2] = ["\\[C]Jedna \\[G]dvě", "\\[Am]tři \\[F]čtyři"];
    const W: [&str; 2] = ["\\[C]Pět \\[G]šest", "\\[Am]sedm \\[F]osm"];
    const R: [&str; 2] = ["\\[F]Refrén \\[G]zní", "\\[C]a zní"];

    fn ids(text: &str) -> Vec<String> {
        proposals(text).into_iter().map(|p| p.id).collect()
    }

    fn applied(text: &str, id: &str) -> String {
        let all = proposals(text);
        let chosen = all.iter().find(|p| p.id == id).expect(id);
        apply(text, &[chosen]).unwrap()
    }

    #[test]
    fn a_verse_repeating_the_chords_of_the_first_can_hide_them() {
        let text = song(&[part("\\beginverse", &V), part("\\beginverse", &W)].concat());
        let ids = ids(&text);
        // After joining the lines in pairs, which keeps every chord.
        assert_eq!(ids[..2], ["joinlines@5", "chordsoff@10"]);
        assert!(ids.contains(&"chordsoffonsmallpage@10".to_string()));
        let out = applied(&text, "chordsoff@10");
        assert!(
            out.contains("\\beginverse\\chordsoff\n    \\[C]Pět"),
            "{out}"
        );
        // Only those bytes changed.
        assert_eq!(out.replacen("\\chordsoff", "", 1), text);
    }

    #[test]
    fn a_part_replaying_the_chords_with_carets_can_hide_them() {
        // Four `^` replay the four chords verse 1 memorised: the same chords.
        let replaying = ["^Pět ^šest", "^sedm ^osm"];
        let text = song(&[part("\\beginverse", &V), part("\\beginverse", &replaying)].concat());
        let all = proposals(&text);
        let p = all
            .iter()
            .find(|p| p.id == "chordsoff@10")
            .expect("chordsoff@10");
        assert!(
            p.description
                .starts_with("verse 2 repeats the chords of verse 1"),
            "{}",
            p.description
        );
        assert_eq!(p.gain_lines, 2);
        assert!(applied(&text, "chordsoff@10").contains("\\beginverse\\chordsoff\n    ^Pět"));
        assert!(ids(&text).contains(&"chordsoffonsmallpage@10".to_string()));

        // Three of four: a progression of its own.
        let fewer = ["^Pět ^šest", "^sedm osm"];
        let text = song(&[part("\\beginverse", &V), part("\\beginverse", &fewer)].concat());
        assert!(!ids(&text).iter().any(|id| id.starts_with("chordsoff")));

        // A `^` beside a chord of its own: not followed.
        let mixed = ["^Pět ^šest", "^sedm \\[F]osm"];
        let text = song(&[part("\\beginverse", &V), part("\\beginverse", &mixed)].concat());
        assert!(!ids(&text).iter().any(|id| id.starts_with("chordsoff")));
    }

    #[test]
    fn carets_replay_the_latest_memorised_chords_of_their_own_kind() {
        // Verse 2 memorises three chords of its own; verse 3 replays them.
        let own = ["\\[D]Pět \\[A]šest", "\\[Hm]sedm osm"];
        let replaying = ["^Devět ^deset", "^jedenáct"];
        let text = song(
            &[
                part("\\beginverse", &V),
                part("\\beginverse\\memorize", &own),
                part("\\beginverse", &replaying),
            ]
            .concat(),
        );
        let all = proposals(&text);
        let p = all
            .iter()
            .find(|p| p.id == "chordsoff@15")
            .expect("chordsoff@15");
        assert!(
            p.description
                .starts_with("verse 3 repeats the chords of verse 2"),
            "{}",
            p.description
        );

        // A chorus's three chords are no verse's to replay.
        let text = song(
            &[
                part("\\beginchorus", &R),
                part("\\beginverse", &V),
                part("\\beginverse", &replaying),
            ]
            .concat(),
        );
        assert!(!ids(&text).iter().any(|id| id.starts_with("chordsoff")));

        // Another type's chords borrowed: not followed.
        let text = song(
            &[
                part("\\beginverse", &V),
                part(
                    "\\beginverse\\usechords{chorus}",
                    &["^Pět ^šest", "^sedm ^osm"],
                ),
            ]
            .concat(),
        );
        assert!(!ids(&text).iter().any(|id| id.starts_with("chordsoff")));
    }

    #[test]
    fn the_first_verse_and_other_progressions_keep_their_chords() {
        let other = ["\\[D]Jiné \\[E]akordy", "\\[A]tady"];
        let text = song(&[part("\\beginverse", &V), part("\\beginverse", &other)].concat());
        assert!(ids(&text).iter().all(|id| !id.starts_with("chordsoff")));
    }

    fn grade_of(text: &str, id: &str) -> &'static str {
        proposals(text)
            .into_iter()
            .find(|p| p.id == id)
            .unwrap_or_else(|| panic!("{id} in {:?}", ids(text)))
            .grade()
    }

    #[test]
    fn leaving_a_part_without_a_chorded_neighbour_is_poor_not_a_last_resort() {
        // Four verses on one progression, the 2nd and 3rd plain: the 4th
        // may go plain too, chords on the first alone. That is poor, but
        // not a last resort (the user), on every paper and on small paper.
        let text = song(
            &[
                part("\\beginverse", &V),
                part("\\beginverse\\chordsoff", &W),
                part("\\beginverse\\chordsoff", &V),
                part("\\beginverse", &W),
            ]
            .concat(),
        );
        assert_eq!(grade_of(&text, "chordsoff@20"), "poor");
        assert_eq!(grade_of(&text, "chordsoffonsmallpage@20"), "poor");
        let all = proposals(&text);
        let p = all.iter().find(|p| p.id == "chordsoff@20").unwrap();
        assert!(
            p.description
                .ends_with("it leaves a verse without chords and none beside it with them"),
            "{}",
            p.description
        );
        // Below every change keeping chords spread out, however far away.
        assert!(p.score < POOR);
        // Above a smaller type, which is the very last.
        let order: Vec<String> = ids(&text);
        let at = |id: &str| order.iter().position(|i| i == id).unwrap();
        assert!(at("chordsoffonsmallpage@20") < at("smalleronsmallpage@5"));

        // Chosen together, they are applied together.
        let text = song(
            &[
                part("\\beginverse", &V),
                part("\\beginverse", &W),
                part("\\beginverse", &V),
            ]
            .concat(),
        );
        let all = proposals(&text);
        let two: Vec<&Proposal> = all.iter().filter(|p| p.kind == "chordsoff").collect();
        assert_eq!(two.len(), 2);
        assert!(apply(&text, &two).is_ok());
    }

    #[test]
    fn stranding_a_neighbour_already_plain_is_poor() {
        // Verse 3 is plain and leans on verse 2; hiding verse 2's chords
        // leaves verse 3 without a chorded neighbour.
        let text = song(
            &[
                part("\\beginverse", &V),
                part("\\beginverse", &W),
                part("\\beginverse\\chordsoff", &V),
            ]
            .concat(),
        );
        assert_eq!(grade_of(&text, "chordsoff@10"), "poor");
        let all = proposals(&text);
        let p = all.iter().find(|p| p.id == "chordsoff@10").unwrap();
        assert_eq!(p.score, UNSPREAD);
    }

    #[test]
    fn a_song_already_breaking_the_rule_can_still_take_a_harmless_change() {
        // Verses 2 and 3 are plain side by side, with verse 1 next to 2 only:
        // verse 3 already breaks the rule. Hiding verse 5's chords, with
        // verse 4 chorded beside it, adds no break; hiding verse 5's
        // neighbour 4 would.
        let text = song(
            &[
                part("\\beginverse", &V),
                part("\\beginverse\\chordsoff", &W),
                part("\\beginverse\\chordsoff", &V),
                part("\\beginverse\\chordsoff", &W),
                part("\\beginverse", &V),
                part("\\beginverse", &W),
            ]
            .concat(),
        );
        let score = |id: &str| {
            proposals(&text)
                .into_iter()
                .find(|p| p.id == id)
                .unwrap()
                .score
        };
        assert!(score("chordsoff@30") >= POOR);
        assert_eq!(score("chordsoff@25"), UNSPREAD);
    }

    #[test]
    fn a_part_off_on_small_paper_goes_off_everywhere_by_trading_the_word() {
        let text = song(
            &[
                part("\\beginverse", &V),
                part("\\beginverse\\chordsoffonsmallpage", &W),
            ]
            .concat(),
        );
        let out = applied(&text, "chordsoff@10");
        assert!(out.contains("\\beginverse\\chordsoff\n"), "{out}");
        assert!(!out.contains("onsmallpage"));
    }

    #[test]
    fn a_chorus_with_the_same_words_becomes_its_reminder() {
        // One chord changed is a slip, not another way to play it.
        let other_chords = ["\\[F]Refrén \\[G]zní", "\\[Am]a zní"];
        let text = song(
            &[
                part("\\beginchorus", &R),
                part("\\beginverse", &V),
                part("\\beginchorus", &other_chords),
            ]
            .concat(),
        );
        let out = applied(&text, "insertchorus*@15");
        assert!(
            out.ends_with("\\endverse\n\n\\insertchorus*\n\n\\endsong\n"),
            "{out}"
        );
    }

    #[test]
    fn a_chorus_with_other_chords_keeps_them() {
        // The chorus sung again a key higher: its reminder would print the
        // words alone, and the player would play the first chorus's chords.
        let up = ["\\[G]Refrén \\[A]zní", "\\[D]a zní"];
        let text = song(&[part("\\beginchorus", &R), part("\\beginchorus", &up)].concat());
        assert!(!ids(&text).iter().any(|id| id.starts_with("insertchorus")));
    }

    #[test]
    fn apostrophes_and_punctuation_do_not_make_new_words() {
        let typed = ["\\[F]Tomorrow I'll \\[G]still be waiting,", "\\[C]a zní"];
        let retyped = [
            "\\[F]Tomorrow Ill \\[G]still be waiting",
            "\\[C]a zní \\[Am]",
        ];
        let text = song(
            &[
                part("\\beginchorus", &typed),
                part("\\beginchorus", &retyped),
            ]
            .concat(),
        );
        assert!(
            ids(&text).contains(&"insertchorus*@10".to_string()),
            "{:?}",
            ids(&text)
        );
    }

    #[test]
    fn a_chorus_a_full_reprint_repeats_keeps_its_chords() {
        // The second chorus has other chords, and `\insertchorus` after it
        // reprints it; shortened, the reprint would bring back the first
        // chorus's chords instead.
        let other_chords = ["\\[D]Refrén \\[E]zní", "\\[A]a zní"];
        let text = song(
            &[
                part("\\beginchorus", &R),
                part("\\beginchorus", &other_chords),
                "\\insertchorus\n\n".to_string(),
            ]
            .concat(),
        );
        assert!(
            !ids(&text).contains(&"insertchorus*@10".to_string()),
            "{:?}",
            ids(&text)
        );
        // The reprint itself may still become the reminder.
        assert!(
            ids(&text).contains(&"insertchorus*@15".to_string()),
            "{:?}",
            ids(&text)
        );
    }

    #[test]
    fn a_chorus_with_new_words_keeps_them() {
        let new_words = ["\\[F]Jiný \\[G]refrén", "\\[C]a zní"];
        let text = song(&[part("\\beginchorus", &R), part("\\beginchorus", &new_words)].concat());
        assert!(!ids(&text).iter().any(|id| id.starts_with("insertchorus")));
    }

    #[test]
    fn a_full_reprint_can_become_the_reminder_and_a_rep_stays() {
        let text = song(
            &[
                part("\\beginchorus", &R),
                "\\insertchorus \\rep{2}\n\n".to_string(),
            ]
            .concat(),
        );
        let out = applied(&text, "insertchorus*@10");
        assert!(out.contains("\\insertchorus* \\rep{2}\n"), "{out}");
    }

    #[test]
    fn numbered_choruses_need_the_same_number() {
        let text = song(&[part("\\beginchorus[1]", &R), part("\\beginchorus[2]", &R)].concat());
        assert!(!ids(&text).iter().any(|id| id.starts_with("insertchorus")));
        let text = song(&[part("\\beginchorus[1]", &R), part("\\beginchorus[1]", &R)].concat());
        let out = applied(&text, "insertchorus*@10");
        assert!(out.contains("\\insertchorus*[1]\n"), "{out}");
    }

    #[test]
    fn smaller_type_goes_before_the_first_part_and_comes_last() {
        let text = song(
            &[
                "\\transpose{-2}\n\n".to_string(),
                part("\\beginverse", &V),
                part("\\beginverse", &W),
            ]
            .concat(),
        );
        let all = proposals(&text);
        let last = all.last().unwrap();
        assert_eq!(last.kind, "smalleronsmallpage");
        let out = apply(&text, &[last]).unwrap();
        assert!(
            out.contains("\\transpose{-2}\n\n\\smalleronsmallpage\n\n\\beginverse\n"),
            "{out}"
        );
        assert!(!ids(&out).iter().any(|id| id.starts_with("smaller")));
    }

    #[test]
    fn strumming_patterns_can_be_hidden_on_small_paper() {
        let strummed = |switch: &str| {
            format!(
                "\\beginsong{{T}}[\n    lang={{czech}},\n    str={{\n            \\strum{{}}{{D-DU-UDU}},\n            % \\strum{{R}}{{DUDU}},\n            \\strum[16]{{R}}{{D-DUD-DU-UD--UDU}},\n        }},\n]\n\n{switch}{}{}\\endsong\n",
                part("\\beginverse", &V),
                part("\\beginverse", &["\\strum{konec}{DUDUDUDU}", "\\[C]Jedna"]),
            )
        };
        let text = strummed("");
        let all = proposals(&text);
        let p = all
            .iter()
            .find(|p| p.kind == "strummingoffonsmallpage")
            .unwrap();
        // Two rows of the block and the note in verse 2; the one commented
        // out prints nothing.
        assert_eq!(p.gain_lines, 3);
        assert_eq!(p.stage, Stage::SmallPaper);
        assert_eq!(p.grade(), "fair");
        // Before the chords hidden in a part, after a chorus reminder.
        assert!(STRUMMING_OFF < REMINDER && STRUMMING_OFF > CHORDS_OFF);
        let out = apply(&text, &[p]).unwrap();
        assert!(
            out.contains("]\n\n\\strummingoffonsmallpage\n\n\\beginverse\n"),
            "{out}"
        );
        assert!(!ids(&out).iter().any(|id| id.starts_with("strumming")));

        // Off already, on any paper: nothing to offer. No patterns: nothing.
        for done in ["\\strummingoff\n", "\\strummingoffonsmallpage\n"] {
            assert!(
                !ids(&strummed(done))
                    .iter()
                    .any(|id| id.starts_with("strumming"))
            );
        }
        let plain = song(&part("\\beginverse", &V));
        assert!(!ids(&plain).iter().any(|id| id.starts_with("strumming")));
    }

    #[test]
    fn all_papers_come_before_small_paper() {
        let text = song(
            &[
                part("\\beginchorus", &R),
                part("\\beginverse", &V),
                part("\\beginverse", &W),
                part("\\beginchorus", &R),
            ]
            .concat(),
        );
        let stages: Vec<Stage> = proposals(&text).iter().map(|p| p.stage).collect();
        let mut sorted = stages.clone();
        sorted.sort();
        assert_eq!(stages, sorted);
        // A glance back to the chorus reads better than chords looked up
        // elsewhere, line after line.
        let kinds: Vec<&str> = proposals(&text).iter().map(|p| p.kind).collect();
        assert_eq!(
            kinds[..4],
            ["joinlines", "joinlines", "insertchorus*", "chordsoff"]
        );
    }

    /// The first proposal, applied, again and again: what a person taking
    /// the recommended step each time ends up with.
    fn plain_verses(mut text: String, steps: usize) -> Vec<usize> {
        for _ in 0..steps {
            let first = proposals(&text)
                .into_iter()
                .find(|p| p.kind == "chordsoff")
                .expect("a chordsoff proposal");
            text = apply(&text, &[&first]).unwrap();
        }
        let scan = scan(&text);
        (1..)
            .zip(scan.parts.iter().filter(|p| p.kind == "verse"))
            .filter(|(_, p)| has_word(&text[p.opening_rest.clone()], "chordsoff"))
            .map(|(n, _)| n)
            .collect()
    }

    #[test]
    fn chords_go_off_alternating_and_late_first() {
        let verses = |n: usize| -> String {
            (0..n)
                .map(|k| part("\\beginverse", if k % 2 == 0 { &V } else { &W }))
                .collect()
        };
        // Four verses: the last first, then the second, never the third.
        assert_eq!(plain_verses(song(&verses(4)), 1), [4]);
        assert_eq!(plain_verses(song(&verses(4)), 2), [2, 4]);
        // Five: the last, then the third.
        assert_eq!(plain_verses(song(&verses(5)), 2), [3, 5]);

        // Then the second costs the plain third its chords right above
        // it: it reads verse 1's, two lines further.
        let text = song(
            &[
                part("\\beginverse", &V),
                part("\\beginverse", &W),
                part("\\beginverse\\chordsoff", &V),
                part("\\beginverse", &W),
                part("\\beginverse\\chordsoff", &V),
            ]
            .concat(),
        );
        let p = proposals(&text)
            .into_iter()
            .find(|p| p.id == "chordsoff@10")
            .unwrap();
        assert_eq!(p.score, CHORDS_OFF - 2 * PER_LINE_AWAY);
    }

    #[test]
    fn a_change_for_every_paper_counts_the_distance_on_small_paper() {
        let text = song(
            &[
                part("\\beginverse", &V),
                part("\\beginverse\\chordsoffonsmallpage", &W),
                part("\\beginverse", &V),
                part("\\beginverse", &W),
            ]
            .concat(),
        );
        let p = proposals(&text)
            .into_iter()
            .find(|p| p.id == "chordsoff@15")
            .unwrap();
        // On A4 verse 3 reads verse 2's chords right above it; on A5, where
        // verse 2 has none, verse 1's, two lines further.
        assert_eq!(
            p.description,
            "verse 3 repeats the chords of verse 2: \\chordsoff"
        );
        assert_eq!(p.score, CHORDS_OFF - 2 * PER_LINE_AWAY);
    }

    #[test]
    fn being_early_never_changes_the_grade_by_itself() {
        let verses: String = (0..8)
            .map(|k| part("\\beginverse", if k % 2 == 0 { &V } else { &W }))
            .collect();
        let p = proposals(&song(&verses))
            .into_iter()
            .find(|p| p.id == "chordsoff@10")
            .unwrap();
        assert_eq!(p.grade(), "fair");

        let choruses: String = (0..8).map(|_| part("\\beginchorus", &R)).collect();
        let p = proposals(&song(&choruses))
            .into_iter()
            .find(|p| p.id == "insertchorus*@10")
            .unwrap();
        assert_eq!(p.grade(), "good");
    }

    #[test]
    fn proposals_name_the_parts_as_the_page_prints_them() {
        let text = song(
            &[
                part("\\beginchorus", &R),
                part("\\beginverse", &V),
                part("\\beginverse*", &["\\[C]Tag"]),
                part("\\beginverse", &W),
                "\\insertchorus\n\n".to_string(),
                part("\\beginchorus", &R),
            ]
            .concat(),
        );
        let said: Vec<String> = proposals(&text)
            .into_iter()
            .filter(|p| p.stage == Stage::AllPapers)
            .map(|p| p.description)
            .collect();
        assert!(
            said.iter()
                .any(|d| d.starts_with("verse 2 repeats the chords of verse 1 (1 line away)")),
            "{said:?}"
        );
        assert!(
            said.iter()
                .any(|d| d.starts_with("the 2nd chorus is reprinted in full")),
            "{said:?}"
        );
        assert!(
            said.iter()
                .any(|d| d.starts_with("the 3rd chorus has the words of the 1st chorus")),
            "{said:?}"
        );
    }

    #[test]
    fn a_numbered_chorus_typed_again_gets_its_numbered_reminder() {
        let first = ["\\[C]Jedna \\[G]dvě", "\\[Am]tři \\[F]čtyři"];
        let second = ["\\[Am]Pět \\[G]šest", "\\[F]sedm \\[E]osm"];
        let text = song(
            &[
                part("\\beginchorus[1]", &first),
                part("\\beginchorus[2]", &second),
                part("\\beginverse", &V),
                part("\\beginchorus[1]", &first),
                part("\\beginchorus[2]", &second),
            ]
            .concat(),
        );
        let said: Vec<String> = proposals(&text)
            .into_iter()
            .filter(|p| p.kind == "insertchorus*")
            .map(|p| p.description)
            .collect();
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said.iter().any(|d| d
            == "the 2nd chorus R1 has the words of the 1st chorus R1: shorten it to \\insertchorus*[1]"));
        assert!(said.iter().any(|d| d
            == "the 2nd chorus R2 has the words of the 1st chorus R2: shorten it to \\insertchorus*[2]"));
    }

    #[test]
    fn the_second_voice_goes_inline_on_large_paper_only() {
        let voiced = [
            "\\[C]Ráno \\[G]{\\multivoice{vstanu}{brzy}}",
            "\\[Am]a půjdu \\[F]{\\multivoice{}{Hej}}",
            "\\[C]{\\multivoice{sám}{}} domů",
        ];
        let text = song(&part("\\beginverse", &voiced));
        let find = |text: &str| {
            proposals(text)
                .into_iter()
                .find(|p| p.kind == "multivoiceinline")
        };
        let p = find(&text).unwrap();
        // Two lines print a second voice; the third's is empty.
        assert_eq!(p.gain_lines, 2);
        assert_eq!(p.checked_papers(), ["a4"]);
        assert!(p.lengthens(Some(6), false) && !p.lengthens(Some(8), false));
        let out = apply(&text, &[&p]).unwrap();
        assert!(
            out.contains("]\n\n\\iflargepaper\\multivoiceinline\\fi\n\n\\beginverse"),
            "{out}"
        );

        // A song that shows it inline on A5 already: inline everywhere.
        let shown = text.replace(
            "\\beginverse",
            "\\multivoiceinlineonsmallpage\n\n\\beginverse",
        );
        let out = apply(&shown, &[&find(&shown).unwrap()]).unwrap();
        assert!(
            out.contains("\n\\multivoiceinline\n\n\\beginverse"),
            "{out}"
        );
        // Inline already, or the voice dropped on purpose: nothing.
        for done in ["\\multivoiceinline", "\\multivoiceoff"] {
            let text = text.replace("\\beginverse", &format!("{done}\n\\beginverse"));
            assert!(find(&text).is_none(), "{done}");
        }
    }

    #[test]
    fn the_second_voice_stays_stacked_where_inline_would_cut_a_word() {
        let find = |lines: &[&str]| {
            proposals(&song(&part("\\beginverse", lines)))
                .into_iter()
                .find(|p| p.kind == "multivoiceinline")
        };
        // Ends of words, or a voice that prints nothing: inline reads fine.
        assert!(
            find(&[
                "Půjdu do{\\multivoice{mů}{hej,}} \\[G]sám",
                "\\[C]{\\multivoice{}{hou}} a {\\multivoice{cesta}{hej}}, já",
                "do{\\multivoice{mů}{}}cesta",
            ])
            .is_some()
        );
        // A letter after the group, chords and braces aside: the word is cut.
        for cut in [
            "Půjdu {\\multivoice{do}{hej,}}mů",
            "Půjdu {\\multivoice{do}{hej,}}\\[G]{mů}",
            "Půjdu {\\multivoice{}{he}}{\\multivoice{domů}{j}}",
        ] {
            assert!(find(&["\\[C]Ráno vstanu", cut]).is_none(), "{cut}");
        }
    }

    fn join_of(text: &str, kind: &str) -> Option<Proposal> {
        proposals(text)
            .into_iter()
            .find(|p| p.kind == "joinlines" && p.description.contains(kind))
    }

    #[test]
    fn lines_of_every_part_of_a_kind_join_in_pairs() {
        let text = song(&[part("\\beginverse", &V), part("\\beginverse", &W)].concat());
        let p = join_of(&text, "verse").unwrap();
        assert_eq!(p.grade(), "good");
        assert!(p.needs_width_check());
        // Both halves have chords: a lyric row and a chord row go per pair.
        assert_eq!(p.gain_lines, 4);
        let out = apply(&text, &[&p]).unwrap();
        assert!(
            out.contains("\\beginverse\n    \\[C]Jedna \\[G]dvě \\[Am]tři \\[F]čtyři\n\\endverse"),
            "{out}"
        );
        assert!(
            out.contains("    \\[C]Pět \\[G]šest \\[Am]sedm \\[F]osm\n"),
            "{out}"
        );
        // It lengthens the verses' lines and no others.
        assert!(p.lengthens(Some(6), false));
        assert!(!p.lengthens(Some(3), false));
        assert!(!p.lengthens(None, true));
    }

    #[test]
    fn a_chorus_reprinted_in_full_is_shortened_on_small_paper_alone() {
        let text = song(
            &[
                part("\\beginverse", &V),
                part("\\beginchorus", &R),
                part("\\beginverse", &W),
                "\\insertchorus\n\n".to_string(),
                part("\\beginverse", &V),
                "\\insertchorus\n\n".to_string(),
            ]
            .concat(),
        );
        let all = proposals(&text);
        let small: Vec<&Proposal> = all
            .iter()
            .filter(|p| p.kind == "insertchorus*onsmallpage")
            .collect();
        assert_eq!(small.len(), 2);
        assert!(small.iter().all(|p| p.stage == Stage::SmallPaper));
        // As readable as the reminder on every paper, so before any chords
        // hidden on small paper.
        let first_hidden = all
            .iter()
            .position(|p| p.stage == Stage::SmallPaper && p.kind.starts_with("chordsoff"))
            .unwrap();
        let reminder = all.iter().position(|p| std::ptr::eq(p, small[0])).unwrap();
        assert!(reminder < first_hidden);

        let out = apply(&text, &[small[0]]).unwrap();
        assert!(
            out.contains("\n\\iflargepaper\\insertchorus\\else\\insertchorus*\\fi\n"),
            "{out}"
        );
        // Tidy leaves it alone, and the other chorus can still be shortened,
        // on small paper or on every paper.
        assert!(
            crate::tex::tidy::tidy(&out)
                .0
                .contains("\n\\iflargepaper\\insertchorus\\else\\insertchorus*\\fi\n")
        );
        let again = ids(&out);
        assert_eq!(
            again
                .iter()
                .filter(|id| id.starts_with("insertchorus*onsmallpage@"))
                .count(),
            1
        );
        assert!(again.iter().any(|id| id.starts_with("insertchorus*@")));
    }

    #[test]
    fn the_lines_sung_after_a_reprint_go_into_both_papers() {
        let text = song(
            &[
                part("\\beginverse", &V),
                part("\\beginchorus", &R),
                part("\\beginverse", &W),
                "\\insertchorus\n\n".to_string(),
                part("\\beginverse", &V),
                "\\insertchorus\n\\plus{\\[F]a zní}\n\\plus{a zní}\n\n".to_string(),
            ]
            .concat(),
        );
        let all = proposals(&text);
        let last = all
            .iter()
            .filter(|p| p.kind == "insertchorus*onsmallpage")
            .max_by_key(|p| p.line)
            .unwrap();
        let out = apply(&text, &[last]).unwrap();
        let wrapped = "\n\\iflargepaper\n    \\insertchorus\n    \\plus{\\[F]a zní}\n    \\plus{a zní}\n\\else\n    \\insertchorus*\n    \\plus{\\[F]a zní}\n    \\plus{a zní}\n\\fi\n";
        assert!(out.contains(wrapped), "{out}");
        // Tidy keeps it, and the other chorus can still be shortened.
        let tidied = crate::tex::tidy::tidy(&out).0;
        assert!(tidied.contains(wrapped), "{tidied}");
        assert!(
            ids(&tidied)
                .iter()
                .any(|id| id.starts_with("insertchorus*onsmallpage@"))
        );

        // On every paper, the reminder keeps its extra lines under it.
        let every = all
            .iter()
            .filter(|p| p.kind == "insertchorus*")
            .max_by_key(|p| p.line)
            .unwrap();
        let out = apply(&text, &[every]).unwrap();
        assert!(
            out.contains("\n\\insertchorus*\n\\plus{\\[F]a zní}\n\\plus{a zní}\n"),
            "{out}"
        );
    }

    #[test]
    fn a_plus_line_playing_a_line_of_the_chorus_can_hide_its_chords() {
        let with = |after: &str| {
            song(
                &[
                    part("\\beginverse", &V),
                    part("\\beginchorus", &R),
                    part("\\beginverse", &W),
                    format!("{after}\n\n"),
                ]
                .concat(),
            )
        };
        // The last line sung again, on line 21.
        let text = with("\\insertchorus\n\\plus{\\[C]a zní znovu}");
        let all = proposals(&text);
        let p = all
            .iter()
            .find(|p| p.id == "chordsoffplus@21")
            .unwrap_or_else(|| panic!("{:?}", all.iter().map(|p| &p.id).collect::<Vec<_>>()));
        assert_eq!(p.score, inside::CHORDS_INSIDE);
        assert_eq!(p.gain_lines, 1);
        let out = apply(&text, &[p]).unwrap();
        assert!(
            out.contains("\\insertchorus\n\\plus{\\chordsoff \\[C]a zní znovu}\n"),
            "{out}"
        );
        assert!(ids(&text).contains(&"chordsoffonsmallpageplus@21".to_string()));
        // Hidden once is hidden.
        assert!(!ids(&out).iter().any(|id| id.contains("plus@")));

        // Chords of its own, a reminder above it, or a line after it.
        for after in [
            "\\insertchorus\n\\plus{\\[D]jinak}",
            "\\insertchorus*\n\\plus{\\[C]a zní znovu}",
            "\\insertchorus\n\\plus{\\[C]a zní znovu}\n\\plus{\\[D]jinak}",
        ] {
            assert!(
                !ids(&with(after)).iter().any(|id| id.contains("plus@")),
                "{after}"
            );
        }
        // Two lines sung again: the last may hide its chords, the one before
        // not (a switch there would hide the last one's too).
        let text = with("\\insertchorus\n\\plus{\\[F]Refrén \\[G]zní}\n\\plus{\\[C]a zní}");
        let found: Vec<String> = ids(&text)
            .into_iter()
            .filter(|id| id.starts_with("chordsoffplus@"))
            .collect();
        assert_eq!(found, ["chordsoffplus@22"]);
    }

    #[test]
    fn a_choruss_own_plus_lines_are_not_reprinted_nor_joined() {
        let own = [R[0], R[1], "\\plus{\\[C]jen jednou}"];
        let text = song(
            &[
                part("\\beginverse", &V),
                part("\\beginchorus", &own),
                part("\\beginverse", &W),
                "\\insertchorus\n\n".to_string(),
            ]
            .concat(),
        );
        let all = proposals(&text);
        // The reprint prints the chorus's two lines and their chords, not
        // the + line: three rows go to the reminder's one.
        let p = all.iter().find(|p| p.kind == "insertchorus*").unwrap();
        assert_eq!(p.gain_lines, 3);
        assert!(
            !all.iter()
                .any(|p| p.kind == "joinlines" && p.description.contains("chorus"))
        );
        assert!(
            unjoinable(&text)
                .iter()
                .any(|r| r.contains("ends in \\plus lines"))
        );
    }

    #[test]
    fn a_songs_own_kind_of_verse_is_named_as_one() {
        assert_eq!(part_name("verseB"), "verse B");
        assert_eq!(part_name("chorus2*"), "chorus 2");
        assert_eq!(part_name("guitarSolo"), "\\beginguitarSolo part");
        assert_eq!(part_name("solo"), "\\beginsolo part");
    }

    #[test]
    fn a_part_of_one_line_does_not_stop_the_others_joining() {
        // A closing hum of one line, without chords, among verses of four.
        let text = song(
            &[
                part("\\beginverse", &[V[0], V[1], W[0], W[1]]),
                part("\\beginverse", &[W[0], W[1], V[0], V[1]]),
                part("\\beginverse\\chordsoff", &["Hmm..."]),
            ]
            .concat(),
        );
        let p = join_of(&text, "verse").expect("joined");
        let out = apply(&text, &[&p]).unwrap();
        assert!(
            out.contains("\\beginverse\\chordsoff\n    Hmm...\n\\endverse"),
            "{out}"
        );
        assert!(unjoinable(&text).is_empty());
    }

    #[test]
    fn an_odd_number_of_lines_keeps_the_last_alone_when_every_part_has_it() {
        // Two half phrases and a whole one, in every verse alike.
        let a = [
            "\\[C]I walk along the river",
            "Down to the old \\[C]mill",
            "Waiting for the \\[Dm]morning train to come",
        ];
        let b = [
            "\\[C]A quiet autumn evening",
            "Shadows on the \\[C]hill",
            "Waiting for the \\[Dm]morning train to come",
        ];
        let text = song(&[part("\\beginverse", &a), part("\\beginverse", &b)].concat());
        let p = join_of(&text, "verse").unwrap();
        assert!(
            p.description
                .contains("the last of its 3 lines staying alone (4 lines into 2)"),
            "{}",
            p.description
        );
        let out = apply(&text, &[&p]).unwrap();
        assert!(
            out.contains("    \\[C]I walk along the river down to the old \\[C]mill\n    Waiting for the \\[Dm]morning train to come\n"),
            "{out}"
        );
        assert!(unjoinable(&text).is_empty());

        // Parts of 3 and of 5 lines would come out unlike: none, and why.
        let five = [a[0], a[1], a[2], b[0], b[1]];
        let text = song(&[part("\\beginverse", &a), part("\\beginverse", &five)].concat());
        assert!(join_of(&text, "verse").is_none());
        assert_eq!(
            unjoinable(&text),
            [
                "verse: the parts have 3 and 5 lines; an odd number pairs only when every part has the same"
            ]
        );
        // A short last line, a hook sung again, would stand out.
        let hook = [
            "\\[C]All the days I waited by the window",
            "Counting every car that passed the gate",
            "\\[F]Come home",
        ];
        let text = song(&part("\\beginchorus", &hook));
        assert!(join_of(&text, "chorus").is_none());
        assert_eq!(
            unjoinable(&text),
            [
                "chorus: the last of its 3 lines is much shorter than two joined, so the lines would come out unequal"
            ]
        );
        // A part of one line has nothing to pair.
        let text = song(&part("\\beginverse", &[a[0]]));
        assert_eq!(unjoinable(&text), ["verse: one line, nothing to pair"]);
    }

    #[test]
    fn a_capital_that_goes_on_a_sentence_is_made_lowercase() {
        let english = |text: String| text.replace("lang={czech}", "lang={english}");
        let a = [
            "\\[C]We walked along the river",
            "Down to the \\[G]mill",
            "\\[C]Then we saw the lights.",
            "Mary was \\[G]there",
        ];
        let b = [
            "\\[C]I knew the way to Mary",
            "Waiting by the \\[G]gate",
            "\\[C]She was going down",
            "I was \\[G]late",
        ];
        let text = english(song(
            &[part("\\beginverse", &a), part("\\beginverse", &b)].concat(),
        ));
        let p = join_of(&text, "verse").unwrap();
        let out = apply(&text, &[&p]).unwrap();
        // "down" is written lowercase elsewhere: sure.
        assert!(out.contains("river down to the"), "{out}");
        // After a sentence's end, and a name, and "I": as they are.
        assert!(out.contains("lights. Mary was"), "{out}");
        assert!(out.contains("down I was"), "{out}");
        // Nowhere else lowercase: made so, but named.
        assert!(out.contains("Mary waiting by"), "{out}");
        assert!(
            p.description.contains(
                "; 2 line starts made lowercase, Waiting though the song nowhere else writes it so: check it is not a name"
            ),
            "{}",
            p.description
        );
        // A quotation starts with its capital; German capitalises nouns.
        let quoted = ["\\[C]And then he said", "\\enquote{Go \\[G]home}"];
        let text = english(song(&part("\\beginverse", &quoted)));
        let out = apply(&text, &[&join_of(&text, "verse").unwrap()]).unwrap();
        assert!(out.contains("said \\enquote{Go"), "{out}");
        let text = song(&part("\\beginverse", &a)).replace("lang={czech}", "lang={german}");
        let out = apply(&text, &[&join_of(&text, "verse").unwrap()]).unwrap();
        assert!(out.contains("river Down"), "{out}");
    }

    #[test]
    fn why_a_kind_is_not_joined_is_said() {
        let commented = ["\\[C]Jedna % dvě", "\\[Am]tři"];
        let text = song(&part("\\beginverse", &commented));
        assert_eq!(
            unjoinable(&text),
            ["verse: line 6 ends in a comment, which would swallow the line joined after it"]
        );
    }

    fn chordlines(text: &str) -> Vec<Proposal> {
        proposals(text)
            .into_iter()
            .filter(|p| p.kind == "chordlines")
            .collect()
    }

    #[test]
    fn a_chord_after_the_last_word_goes_where_the_other_parts_have_it() {
        let v = ["\\[C]Jedna \\[G]dvě", "\\[Am]tři čtyři \\[F]", "\\[C]pět"];
        let w = [
            "\\[C]Šest \\[G]sedm",
            "\\[Am]osm devět",
            "\\[F]deset \\[C]jedenáct",
        ];
        let text = song(
            &[
                part("\\beginverse", &v),
                part("\\beginverse", &w),
                part("\\beginverse", &w),
            ]
            .concat(),
        );
        // Two of three break before F: the first verse goes their way.
        let found = chordlines(&text);
        assert_eq!(found.len(), 1, "{found:?}");
        let p = &found[0];
        assert_eq!(p.grade(), "correction");
        assert_eq!(
            p.description,
            "verse 1 splits its chords across the lines unlike verse 2: F from the end of line 7 to the start of line 8"
        );
        let out = apply(&text, &[p]).unwrap();
        assert!(
            out.contains("    \\[Am]tři čtyři\n    \\[F]\\[C]pět\n") == false,
            "{out}"
        );
        assert!(
            out.contains("    \\[Am]tři čtyři\n    \\[F] \\[C]pět\n"),
            "{out}"
        );
        assert!(chordlines(&out).is_empty());

        // The other way: a chord before the first word goes up.
        let text = song(
            &[
                part("\\beginverse", &v),
                part("\\beginverse", &v),
                part("\\beginverse", &w),
            ]
            .concat(),
        );
        let found = chordlines(&text);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].description.starts_with("verse 3 splits"),
            "{}",
            found[0].description
        );
        let out = apply(&text, &[&found[0]]).unwrap();
        assert!(
            out.contains("    \\[Am]osm devět \\[F]\n    deset \\[C]jedenáct\n"),
            "{out}"
        );

        // Marked right, it is not found again.
        let edit = dismissal(&text, &found[0]).unwrap();
        let mut marked = text.clone();
        marked.replace_range(edit.span.clone(), &edit.replacement);
        assert!(chordlines(&marked).is_empty());
    }

    #[test]
    fn a_chord_sung_inside_a_line_is_not_moved() {
        // F is sung on "čtyři" in one verse and on "deset" in the other:
        // a different melody, maybe, and no clean move either way.
        let v = ["\\[C]Jedna \\[G]dvě", "\\[Am]tři \\[F]čtyři", "\\[C]pět"];
        let w = [
            "\\[C]Šest \\[G]sedm",
            "\\[Am]osm devět",
            "\\[F]deset \\[C]jedenáct",
        ];
        let text = song(&[part("\\beginverse", &v), part("\\beginverse", &w)].concat());
        assert!(chordlines(&text).is_empty());
        // Different chords: nothing to compare.
        let x = [
            "\\[C]Šest \\[G]sedm",
            "\\[Am]osm devět",
            "\\[E]deset \\[C]jedenáct",
        ];
        let text = song(&[part("\\beginverse", &v), part("\\beginverse", &x)].concat());
        assert!(chordlines(&text).is_empty());
    }

    #[test]
    fn lines_join_only_where_every_part_of_the_kind_can() {
        let odd = ["\\[C]Jedna", "\\[G]dvě", "\\[Am]tři"];
        let text = song(&[part("\\beginverse", &V), part("\\beginverse", &odd)].concat());
        assert!(join_of(&text, "verse").is_none());

        // A comment would swallow the line joined after it; the comment of
        // a pair's second line stays at its end.
        let commented = ["\\[C]Jedna % dvě", "\\[Am]tři"];
        let text = song(&part("\\beginverse", &commented));
        assert!(join_of(&text, "verse").is_none());
        let commented = ["\\[C]Jedna", "\\[Am]tři % čtyři"];
        let text = song(&part("\\beginverse", &commented));
        let out = apply(&text, &[&join_of(&text, "verse").unwrap()]).unwrap();
        assert!(out.contains("\\[C]Jedna \\[Am]tři % čtyři\n"), "{out}");

        for line in ["\\rep{2}", "\\chordson", "\\textnote{x}", "\\iflargepaper"] {
            let lines = [&format!("\\[C]Jedna {line}") as &str, "\\[Am]tři"];
            let text = song(&part("\\beginverse", &lines));
            assert!(join_of(&text, "verse").is_none(), "{line}");
        }
        // A repeat sign at the end of the part stays at its end.
        let lines = ["\\[C]Jedna", "\\[Am]tři \\rep{2}"];
        assert!(join_of(&song(&part("\\beginverse", &lines)), "verse").is_some());

        // A gap between lines means something.
        let text = song("\\beginverse\n    \\[C]Jedna\n\n    \\[Am]tři\n\\endverse\n\n");
        assert!(join_of(&text, "verse").is_none());
    }

    #[test]
    fn of_two_verses_in_a_row_the_second_loses_its_chords() {
        // 1 2 R 3 4 R 5: verses 4 and 2, never 3 or 5, which the reader
        // meets coming back from the chorus.
        let text = song(
            &[
                part("\\beginverse", &V),
                part("\\beginverse", &W),
                part("\\beginchorus", &R),
                part("\\beginverse", &V),
                part("\\beginverse", &W),
                "\\insertchorus\n\n".to_string(),
                part("\\beginverse", &V),
            ]
            .concat(),
        );
        assert_eq!(plain_verses(text.clone(), 1), [4]);
        assert_eq!(plain_verses(text.clone(), 2), [2, 4]);
        let p = proposals(&text)
            .into_iter()
            .find(|p| p.id == "chordsoff@20")
            .unwrap();
        // Verse 3 would read verse 2's chords across the chorus.
        assert_eq!(
            p.description,
            "verse 3 repeats the chords of verse 2 (2 lines away): \\chordsoff"
        );
        assert_eq!(p.grade(), "fair");
    }

    #[test]
    fn a_layout_in_a_corner_is_left_by_moving_the_chords() {
        // 1 2 R 3- 4 R 5: the verse after the chorus is plain. Better than
        // hiding one more is hiding 2 and 4 and showing 3 again.
        let text = song(
            &[
                part("\\beginverse", &V),
                part("\\beginverse", &W),
                part("\\beginchorus", &R),
                part("\\beginverse\\chordsoff", &V),
                part("\\beginverse", &W),
                "\\insertchorus\n\n".to_string(),
                part("\\beginverse", &V),
            ]
            .concat(),
        );
        let p = proposals(&text)
            .into_iter()
            .find(|p| p.kind == "chordsoff")
            .unwrap();
        assert_eq!(p.id, "chordsoff@10+25-20");
        assert_eq!(
            p.description,
            "hide the chords of verse 2 and verse 4 and show them again in verse 3, so the verses without chords are nearer to theirs: \\chordsoff"
        );
        assert_eq!(p.grade(), "fair");
        // Each reads its chords right above it: verse 2 verse 1's, and
        // verse 4 verse 3's.
        let lines: Vec<usize> = p.sources.iter().map(|s| s.line).collect();
        assert_eq!(lines, [5, 20]);
        let out = apply(&text, &[&p]).unwrap();
        assert_eq!(plain_verses(out, 0), [2, 4]);
    }

    #[test]
    fn chords_go_where_they_are_nearest_and_stay_at_the_beginning() {
        let chorus = || part("\\beginchorus", &R);
        let again = || "\\insertchorus\n\n".to_string();
        let verse = || part("\\beginverse", &V);
        // V R V R V R: every verse is a chorus away from the one before, so
        // the last loses its chords.
        let text = song(&[verse(), chorus(), verse(), again(), verse(), again()].concat());
        assert_eq!(plain_verses(text, 1), [3]);
        // V V R V V R V V R: the second of the last pair, right below the
        // chords it repeats.
        let pairs: String = [verse(), verse(), chorus()]
            .into_iter()
            .chain((0..2).flat_map(|_| [verse(), verse(), again()]))
            .collect();
        assert_eq!(plain_verses(song(&pairs), 1), [6]);
        assert_eq!(plain_verses(song(&pairs), 3), [2, 4, 6]);
    }

    #[test]
    fn a_part_with_the_choruss_words_may_become_a_chorus() {
        // A modulated chorus came in as unnumbered verses.
        let up = ["\\[G]Refrén \\[A]zní", "\\[D]a zní"];
        let text = song(
            &[
                part("\\beginchorus", &R),
                part("\\beginverse", &V),
                part("\\beginverse*", &up),
                part("\\beginverse*", &up),
            ]
            .concat(),
        );
        let found: Vec<Proposal> = proposals(&text)
            .into_iter()
            .filter(|p| p.kind == "restructure")
            .collect();
        // Each is a decision of its own.
        let ids: Vec<&str> = found.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["restructure@20", "restructure@15"]);
        let first = found.iter().find(|p| p.id == "restructure@15").unwrap();
        assert_eq!(
            first.description,
            "the 1st unnumbered verse has the words of the 1st chorus: if it is the chorus sung again, make it a chorus"
        );
        // It only becomes a chorus, with its chords; the copy after it is
        // then a chorus typed out again, which tidy reprints.
        let out = apply(&text, &[first]).unwrap();
        assert!(
            out.contains("\\beginchorus\n    \\[G]Refrén \\[A]zní\n    \\[D]a zní\n\\endchorus\n\n\\beginverse*\n"),
            "{out}"
        );
        let second = proposals(&out)
            .into_iter()
            .find(|p| p.id == "restructure@20")
            .unwrap();
        assert!(second.description.contains("the words of the 2nd chorus"));

        // Before any chorus: nothing to restructure.
        let text = song(&[part("\\beginverse*", &R), part("\\beginchorus", &R)].concat());
        assert!(!proposals(&text).iter().any(|p| p.kind == "restructure"));
    }

    #[test]
    fn rows_played_again_print_once_with_their_count() {
        let row = "| \\[Am]\\[] | \\[G]\\[] |";
        let text = song(&part(
            "\\begininstrumental",
            &[
                row,
                row,
                &format!("{row} \\rep{{2}}"),
                "| \\[C]\\[] | \\[F]\\[] |",
                row,
            ],
        ));
        let p = proposals(&text)
            .into_iter()
            .find(|p| p.kind == "rep")
            .unwrap();
        assert_eq!(p.id, "rep@6");
        assert_eq!(p.gain_lines, 2);
        assert_eq!(p.grade(), "good");
        let out = apply(&text, &[&p]).unwrap();
        assert!(
            out.contains(&format!(
                "\\begininstrumental\n    {row} \\rep{{4}}\n    | \\[C]\\[] | \\[F]\\[] |\n    {row}\n\\endinstrumental"
            )),
            "{out}"
        );
    }

    #[test]
    fn rows_that_replay_chords_are_not_alike() {
        let row = "| ^\\[] | ^\\[] |";
        let text = song(&part("\\begininstrumental", &[row, row]));
        assert!(!proposals(&text).iter().any(|p| p.kind == "rep"));
        // Nor are sung lines: a repeated sung line is the singer's.
        let text = song(&part("\\beginverse", &["\\[C]La la", "\\[C]La la"]));
        assert!(!proposals(&text).iter().any(|p| p.kind == "rep"));
    }

    #[test]
    fn instrumental_rows_join_at_one_bar_line() {
        let text = song(&part(
            "\\begininstrumental",
            &["| \\[Am]\\[] | \\[G]\\[] |", "| \\[C]\\[] | \\[F]\\[] |"],
        ));
        let p = proposals(&text)
            .into_iter()
            .find(|p| p.kind == "joinlines")
            .unwrap();
        assert_eq!(p.gain_lines, 1);
        let out = apply(&text, &[&p]).unwrap();
        assert!(
            out.contains("    | \\[Am]\\[] | \\[G]\\[] | \\[C]\\[] | \\[F]\\[] |\n"),
            "{out}"
        );
        // A row repeated on its own would come to repeat both.
        let text = song(&part(
            "\\begininstrumental",
            &["| \\[Am]\\[] |", "| \\[C]\\[] | \\rep{2}"],
        ));
        assert!(!proposals(&text).iter().any(|p| p.kind == "joinlines"));
    }

    #[test]
    fn a_part_cut_short_or_ending_on_no_chord_repeats_the_chords() {
        let short = ["\\[F]Refrén \\[G]zní"];
        let stop = ["\\[F]Refrén \\[G]zní", "\\[C]a zní \\[\\nochord]"];
        let other = ["\\[F]Refrén \\[G]zní", "\\[Am]a zní"];
        let text = song(
            &[
                part("\\beginchorus", &R),
                part("\\beginverse", &V),
                part("\\beginchorus", &short),
                part("\\beginverse", &V),
                part("\\beginchorus", &stop),
                part("\\beginverse", &V),
                part("\\beginchorus", &other),
            ]
            .concat(),
        );
        let ids = ids(&text);
        assert!(ids.contains(&"chordsoff@15".to_string()), "{ids:?}");
        assert!(ids.contains(&"chordsoff@24".to_string()), "{ids:?}");
        // A chord played otherwise is not one to read elsewhere.
        assert!(!ids.contains(&"chordsoff@34".to_string()), "{ids:?}");
    }

    fn czech_join(lines: &[&str]) -> (String, Proposal) {
        let text = song(&part("\\beginverse", lines));
        let p = proposals(&text)
            .into_iter()
            .find(|p| p.kind == "joinlines")
            .unwrap();
        (apply(&text, &[&p]).unwrap(), p)
    }

    #[test]
    fn joined_lines_take_the_comma_the_language_wants() {
        // Before "že": a comma, after the last word and before its chords.
        let (out, p) = czech_join(&["\\[C]Vím to \\[G]dobře\\[Am]", "\\[F]že se vrátíš"]);
        assert!(
            out.contains("    \\[C]Vím to \\[G]dobře,\\[Am] \\[F]že se vrátíš\n"),
            "{out}"
        );
        assert!(
            p.description.ends_with("; a comma at the end of line 6"),
            "{}",
            p.description
        );
        // Before "a": none.
        let (out, _) = czech_join(&["\\[C]Jdu domů", "a \\[G]zpívám"]);
        assert!(out.contains("    \\[C]Jdu domů a \\[G]zpívám\n"), "{out}");
        // Punctuation already there stays as it is.
        let (out, _) = czech_join(&["\\[C]Jdu domů,", "\\[G]zpívám"]);
        assert!(out.contains("    \\[C]Jdu domů, \\[G]zpívám\n"), "{out}");
        // Where no rule tells, the line is named.
        let (out, p) = czech_join(&["\\[C]Jdu domů", "\\[G]zpívám"]);
        assert!(out.contains("    \\[C]Jdu domů \\[G]zpívám\n"), "{out}");
        assert!(
            p.description
                .ends_with("; line 6 may want a comma at its end"),
            "{}",
            p.description
        );
    }

    #[test]
    fn a_finding_marked_right_is_not_found_again() {
        let text = song(
            &[
                part("\\beginverse", &["\\[C]Vím že se vrátíš", "a \\[G]zpívám"]),
                part("\\beginverse", &["\\[C]Vím že se vrátíš", "a \\[G]zpívám"]),
            ]
            .concat(),
        );
        let found: Vec<Proposal> = proposals(&text)
            .into_iter()
            .filter(|p| p.kind == "comma")
            .collect();
        assert_eq!(found.len(), 2);
        // The mark goes on a line of its own above, indented like the line,
        // and names the kind it confirms.
        let edit = dismissal(&text, &found[0]).unwrap();
        let mut marked = text.clone();
        marked.replace_range(edit.span.clone(), &edit.replacement);
        assert!(
            marked.contains("\\beginverse\n    % nocheck comma\n    \\[C]Vím že"),
            "{marked}"
        );
        let left: Vec<String> = proposals(&marked)
            .into_iter()
            .filter(|p| p.kind == "comma")
            .map(|p| p.id)
            .collect();
        assert_eq!(left.len(), 1, "{left:?}");
        let commas = |t: &str| proposals(t).iter().filter(|p| p.kind == "comma").count();
        // Another kind is not confirmed by it, a bare mark (older songs)
        // confirms every kind, and several kinds share one mark.
        let mark =
            |kinds: &str| text.replacen("\\[C]Vím že", &format!("{kinds}\n    \\[C]Vím že"), 1);
        let other = mark("% nocheck typo");
        assert_eq!(commas(&other), 2);
        let bare = mark("% nocheck");
        assert_eq!(commas(&bare), 1);
        let both = mark("% nocheck typo comma");
        assert_eq!(commas(&both), 1);
        // A kinded mark already above: the new kind joins it.
        let typo_marked = mark("% nocheck typo");
        let comma = proposals(&typo_marked)
            .into_iter()
            .filter(|p| p.kind == "comma")
            .min_by_key(|p| p.line) // the first verse's, under the mark
            .unwrap();
        let edit = dismissal(&typo_marked, &comma).unwrap();
        let mut joined = typo_marked.clone();
        joined.replace_range(edit.span.clone(), &edit.replacement);
        assert!(joined.contains("% nocheck typo comma\n"), "{joined}");
        // A kinded mark elsewhere is about its own line only, no longer the
        // whole song.
        let elsewhere = text.replacen("\\beginverse", "% nocheck comma\n\\beginverse", 1);
        assert_eq!(commas(&elsewhere), 2);
        assert_eq!(nocheck_kinds("  % nocheck"), Some(vec![]));
        let two: Vec<String> = vec!["comma".into(), "typo".into()];
        assert_eq!(nocheck_kinds("%nocheck comma typo"), Some(two));
        assert_eq!(nocheck_kinds("% nocheckx"), None);
        assert_eq!(nocheck_kinds("\\[C]la % nocheck"), None);
        // A mark inside a part goes along above a joined line.
        let (out, _) = czech_join(&["\\[C]Jdu domů", "% nocheck", "a \\[G]zpívám"]);
        assert!(
            out.contains("    % nocheck\n    \\[C]Jdu domů a \\[G]zpívám\n"),
            "{out}"
        );
    }

    #[test]
    fn every_proposal_has_its_rating() {
        let text = song(
            &[
                part("\\beginchorus", &R),
                part("\\beginverse", &V),
                part("\\beginverse", &W),
                part("\\beginchorus", &R),
            ]
            .concat(),
        );
        // The second chorus can lose its chords as well as be shortened.
        let mut grades: Vec<(&str, &str)> = proposals(&text)
            .iter()
            .map(|p| (p.kind, p.grade()))
            .collect();
        grades.dedup();
        assert_eq!(
            grades,
            [
                ("joinlines", "good"),
                ("insertchorus*", "good"),
                ("chordsoff", "fair"),
                ("chordsoffonsmallpage", "fair"),
                ("smalleronsmallpage", "last resort"),
            ]
        );
    }

    #[test]
    fn overlapping_proposals_are_refused_together() {
        let text = song(&[part("\\beginchorus", &R), part("\\beginchorus", &R)].concat());
        let all = proposals(&text);
        let both: Vec<&Proposal> = all
            .iter()
            .filter(|p| p.kind == "chordsoff" || p.kind == "insertchorus*")
            .collect();
        assert_eq!(both.len(), 2);
        assert!(apply(&text, &both).is_err());
    }

    #[test]
    fn a_part_hiding_its_last_lines_can_still_hide_them_all() {
        // Verse 2 hides its repeated lines on small paper already. Hiding
        // the whole verse (it repeats verse 1) is still offered, or the
        // first step would lead into a corner where only a smaller type is
        // left.
        let half = [
            TWICE[0],
            TWICE[1],
            "\\chordsoffonsmallpage",
            TWICE[2],
            TWICE[3],
        ];
        let text = song(&[part("\\beginverse", &TWICE), part("\\beginverse", &half)].concat());
        let all = proposals(&text);
        let small = all
            .iter()
            .find(|p| p.kind == "chordsoffonsmallpage")
            .expect("the whole verse offered");
        // Small paper shows two of its chord rows still, A4 all four.
        assert_eq!(small.gain_lines, 2);
        let every = all
            .iter()
            .find(|p| p.kind == "chordsoff")
            .expect("on every paper too");
        assert_eq!(every.gain_lines, 4);
        // The switch goes on the opening line, and the one inside, hiding
        // no more, goes.
        let out = apply(&text, &[small]).unwrap();
        assert!(
            out.contains("\\beginverse\\chordsoffonsmallpage\n"),
            "{out}"
        );
        assert_eq!(out.matches("\\chordsoffonsmallpage").count(), 1, "{out}");
        let out = apply(&text, &[every]).unwrap();
        assert!(out.contains("\\beginverse\\chordsoff\n"), "{out}");
        assert!(!out.contains("\\chordsoffonsmallpage"), "{out}");
        // Hidden on large paper inside, the lines stay hidden there when
        // the verse goes off on small paper alone.
        let off = text.replace("    \\chordsoffonsmallpage\n", "    \\chordsoff\n");
        let all = proposals(&off);
        let small = all
            .iter()
            .find(|p| p.kind == "chordsoffonsmallpage")
            .expect("offered");
        let out = apply(&off, &[small]).unwrap();
        assert!(out.contains("    \\chordsoff\n"), "{out}");
    }

    /// Four lines going G C, D G twice: the last two repeat the first two.
    const TWICE: [&str; 4] = [
        "\\[G]Walking down the \\[C]lane",
        "\\[D]looking at the \\[G]rain,",
        "\\[G]talking to the \\[C]crowd",
        "\\[D]singing it out \\[G]loud.",
    ];

    #[test]
    fn lines_repeating_the_first_lines_of_their_part_hide_their_chords() {
        let text = song(&part("\\beginverse", &TWICE));
        let all = proposals(&text);
        let p = all
            .iter()
            .find(|p| p.id == "chordsoffonsmallpageinside@8")
            .expect("offered on small paper");
        assert_eq!(p.gain_lines, 2);
        assert_eq!(p.score, 75);
        assert_eq!(
            p.description,
            "lines 8–9 of verse 1 play the chords of lines 6–7 again: \\chordsoffonsmallpage before line 8"
        );
        assert!(ids(&text).contains(&"chordsoffinside@8".to_string()));
        let out = applied(&text, "chordsoffonsmallpageinside@8");
        assert!(out.contains("rain,\n    \\chordsoffonsmallpage\n    \\[G]talking"));
        // Once there, it is not offered again.
        assert!(!ids(&out).iter().any(|id| id.contains("inside")));
    }

    #[test]
    fn the_fewest_lines_that_repeat_to_the_end_are_kept() {
        let lines = ["\\[D]One \\[A]two", "\\[Hm]three \\[G]four"].repeat(3);
        let text = song(&part("\\beginverse", &lines));
        assert!(ids(&text).contains(&"chordsoffonsmallpageinside@8".to_string()));
    }

    #[test]
    fn a_chord_still_sounding_need_not_be_written_again() {
        // The third line starts on the Am the second ended on.
        let lines = [
            "Your \\[Am]house is by the \\[C]lake",
            "and \\[G]I can hear it \\[Am]wake,",
            "the door is open \\[C]wide",
            "and \\[G]I can see in\\[Am]side.",
        ];
        let text = song(&part("\\beginverse", &lines));
        assert!(ids(&text).contains(&"chordsoffonsmallpageinside@8".to_string()));
    }

    #[test]
    fn lines_with_other_chords_keep_them() {
        let mut lines = TWICE;
        lines[3] = "\\[D]singing it out \\[Em]loud.";
        let text = song(&part("\\beginverse", &lines));
        assert!(!ids(&text).iter().any(|id| id.contains("inside")));
    }

    #[test]
    fn a_part_hiding_its_repeat_still_shows_its_chords_to_the_next() {
        let text = song(&[part("\\beginverse", &TWICE), part("\\beginverse", &TWICE)].concat());
        let out = applied(&text, "chordsoffonsmallpageinside@8");
        // The second verse can still read its chords from the first.
        assert!(
            ids(&out).contains(&"chordsoff@13".to_string()),
            "{:?}",
            ids(&out)
        );
        // But the part and its switch are not changed twice at once.
        let all = proposals(&text);
        let both: Vec<&Proposal> = all
            .iter()
            .filter(|p| p.id == "chordsoffonsmallpageinside@8" || p.id == "joinlines@5")
            .collect();
        assert_eq!(both.len(), 2, "{:?}", ids(&text));
        assert!(apply(&text, &both).is_err());
    }

    /// Six lines with the chords switched off after `at` of them.
    fn switched(at: usize, word: &str) -> String {
        let lines = [
            "\\[C]walking down the \\[G]lane,",
            "\\[Am]looking at the \\[F]rain,",
            "\\[C]talking to the \\[G]crowd,",
            "\\[Am]singing it out \\[F]loud,",
            "\\[C]waiting for the \\[G]train,",
            "\\[Am]coming home a\\[F]gain.",
        ];
        let mut with: Vec<&str> = lines.to_vec();
        with.insert(at, word);
        song(&part("\\beginverse", &with))
    }

    fn joined(text: &str) -> (Proposal, String) {
        let p = proposals(text)
            .into_iter()
            .find(|p| p.kind == "joinlines")
            .unwrap_or_else(|| panic!("{:?}", ids(text)));
        let out = apply(text, &[&p]).unwrap();
        (p, out)
    }

    #[test]
    fn a_switch_between_two_pairs_stays_between_them() {
        let (p, out) = joined(&switched(2, "\\chordsoffonsmallpage"));
        assert!(
            out.contains(
                "\\beginverse\n    \\[C]walking down the \\[G]lane, \\[Am]looking at the \\[F]rain,\n    \\chordsoffonsmallpage\n    \\[C]talking"
            ),
            "{out}"
        );
        assert!(!p.description.contains("moved"), "{}", p.description);
        // Only the first pair shows two chord rows that become one.
        assert_eq!(p.gain_lines, 4);
    }

    #[test]
    fn a_switch_inside_a_pair_goes_after_it_so_the_chords_show_over_the_whole_line() {
        let (p, out) = joined(&switched(3, "\\chordsoff"));
        assert!(
            out.contains(
                "\\[C]talking to the \\[G]crowd, \\[Am]singing it out \\[F]loud,\n    \\chordsoff\n    \\[C]waiting"
            ),
            "{out}"
        );
        assert_eq!(out.matches("\\chordsoff").count(), 1, "{out}");
        assert!(
            p.description
                .contains("\\chordsoff at line 9 moved after the joined line"),
            "{}",
            p.description
        );
        assert_eq!(p.gain_lines, 5);
    }

    #[test]
    fn chords_switched_back_on_inside_a_pair_go_on_before_it() {
        let text = switched(3, "\\chordson").replace("\\beginverse\n", "\\beginverse\\chordsoff\n");
        let (p, out) = joined(&text);
        assert!(
            out.contains(
                "rain,\n    \\chordson\n    \\[C]talking to the \\[G]crowd, \\[Am]singing"
            ),
            "{out}"
        );
        assert!(p.description.contains("moved before"), "{}", p.description);
    }

    #[test]
    fn a_switch_inside_the_last_pair_has_nothing_left_to_hide() {
        let (p, out) = joined(&switched(5, "\\chordsoff"));
        assert!(!out.contains("\\chordsoff"), "{out}");
        assert!(p.description.contains("dropped"), "{}", p.description);
    }

    #[test]
    fn a_switch_before_the_line_left_alone_stays_before_it() {
        // Five lines: the switch after the third goes before the fifth.
        let text = song(&part(
            "\\beginverse",
            &[
                "\\[C]walking down the \\[G]lane and on and on,",
                "\\[Am]looking at the \\[F]rain,",
                "\\[C]talking to the \\[G]crowd,",
                "\\chordsoff",
                "\\[Am]singing it out \\[F]loud,",
                "\\[C]waiting for the \\[G]train to take me home again.",
            ],
        ));
        let (_, out) = joined(&text);
        assert!(
            out.contains("loud,\n    \\chordsoff\n    \\[C]waiting"),
            "{out}"
        );
    }

    #[test]
    fn reminders_in_a_row_print_once_with_their_count() {
        let text = song(
            &[
                part("\\beginchorus", &["\\[C]Hello \\[G]there,", "\\[F]hello"]),
                "\\insertchorus*\n\n\\insertchorus* \\rep{2}\n\\insertchorus*\n\n".into(),
                part("\\beginverse", &["\\[C]A verse"]),
            ]
            .concat(),
        );
        let p = proposals(&text)
            .into_iter()
            .find(|p| p.kind == "rep")
            .unwrap_or_else(|| panic!("{:?}", ids(&text)));
        assert_eq!(p.id, "rep@10");
        assert_eq!(p.gain_lines, 2);
        assert!(
            p.description.contains("3 times in a row"),
            "{}",
            p.description
        );
        let out = apply(&text, &[&p]).unwrap();
        assert!(
            out.contains("\\endchorus\n\n\\insertchorus* \\rep{4}\n\n\\beginverse"),
            "{out}"
        );
        assert!(!proposals(&out).iter().any(|p| p.kind == "rep"));
    }

    #[test]
    fn different_reminders_or_something_between_keep_them_apart() {
        let chorus = |n: &str| part(&format!("\\beginchorus[{n}]"), &["\\[C]Hello"]);
        let numbered = [
            chorus("1"),
            chorus("2"),
            "\\insertchorus*[1]\n\\insertchorus*[2]\n".into(),
        ];
        let between = [
            chorus("1"),
            "\\insertchorus*\n% the band plays\n\\insertchorus*\n".into(),
        ];
        let conditional = [
            chorus("1"),
            "\\insertchorus*\n\\iflargepaper\\insertchorus*\\fi\n".into(),
        ];
        for parts in [&numbered[..], &between[..], &conditional[..]] {
            let text = song(&parts.concat());
            assert!(!proposals(&text).iter().any(|p| p.kind == "rep"), "{text}");
        }
    }

    /// Fails with the first id two proposals of a song share.
    fn assert_distinct(ids: &[String], song: &str) {
        let mut seen = std::collections::HashSet::new();
        for id in ids {
            assert!(seen.insert(id), "{song}: {id} twice in {ids:?}");
        }
    }

    /// `apply --id` finds a proposal by its id, so no two may share one:
    /// a song with findings of many kinds, several on one line.
    #[test]
    fn every_proposal_has_an_id_of_its_own() {
        let row = "| \\[Am]\\[] | \\[G]\\[] |";
        let text = song(
            &[
                part("\\begininstrumental", &[row, row]),
                part("\\beginverse", &V),
                part(
                    "\\beginchorus",
                    &["\\[C]Hello \\[G]there,", "\\[F]hello I'll stay"],
                ),
                part("\\beginverse", &W),
                part(
                    "\\beginchorus",
                    &["\\[C]Hello \\[G]there,", "\\[F]hello Ill stay"],
                ),
                part(
                    "\\beginverse",
                    &["\\[C]vím že přijdeš když zavolám", "\\[G]a vím že víš"],
                ),
            ]
            .concat(),
        );
        let ids = ids(&text);
        assert_distinct(&ids, "the song");
        // The kinds the song was built to have are there to be told apart.
        for kind in ["rep@", "chordsoff", "typo@", "comma@"] {
            assert!(ids.iter().any(|id| id.starts_with(kind)), "{kind}: {ids:?}");
        }
    }

    /// The same over every song in the songbook next door. Run with
    /// `cargo test -- --ignored`.
    #[test]
    #[ignore = "reads ../ZubuvZpevnik"]
    fn every_songbook_song_gets_distinct_proposal_ids() {
        for file in super::super::songbook_songs() {
            let text = std::fs::read_to_string(&file).unwrap();
            assert_distinct(&ids(&text), &file.display().to_string());
        }
    }

    /// Every proposal on every songbook song applies, changes the song,
    /// and leaves one that can be asked again: no proposal names bytes it
    /// cannot replace, and none leaves a song a generator trips on. Run
    /// with `cargo test -- --ignored`.
    #[test]
    #[ignore = "reads ../ZubuvZpevnik"]
    fn every_songbook_proposal_applies() {
        for file in super::super::songbook_songs() {
            let text = std::fs::read_to_string(&file).unwrap();
            for p in proposals(&text) {
                // A typo with a chord inside the word is fixed by hand.
                if p.edits.is_empty() {
                    continue;
                }
                let out = apply(&text, &[&p])
                    .unwrap_or_else(|e| panic!("{}: {}: {e}", file.display(), p.id));
                assert_ne!(out, text, "{}: {} changed nothing", file.display(), p.id);
                proposals(&out);
            }
        }
    }
}

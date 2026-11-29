use super::SongParser;
use super::text::{meter_of, parse_body, shorten_minor_name};
use crate::models::{Song, Strum};
use scraper::{Html, Selector};
use serde_json::Value;

/// Parses the chord sheets of ultimate-guitar.com.
///
/// The page holds no song in its HTML — it ships a JSON blob in
/// `<div class="js-store" data-content="...">` that the site's own scripts
/// render, and the sheet lives in it under
/// `store.page.data.tab_view.wiki_tab.content`.
///
/// Beside it, `store.page.data.tab_view.strummings` holds the strumming
/// patterns the site draws above the sheet (`strumming`), and
/// `store.page.data.tab_view.meta` holds what the site prints in
/// the sheet's header — the fret the capo is on, the tuning, the key. None of
/// the three need be written into the sheet itself, and the capo regularly is
/// not, so the header is read before the tabber's remark is.
///
/// That content is the familiar "chords over lyrics" layout dressed in the
/// site's markup: `[ch]..[/ch]` around every chord, `[tab]..[/tab]` around a
/// chord/lyric pair and `[Verse 1]`-style section markers. All four tags are
/// rendered as nothing at all, so dropping them leaves plain text with every
/// chord still in its original column — which is exactly what the shared text
/// parser reads.
pub struct UltimateGuitarComParser;

impl SongParser for UltimateGuitarComParser {
    fn parse(&self, url: &str, html_content: &str) -> Song {
        let store = extract_store(html_content);
        let data = store
            .as_ref()
            .and_then(|store| store.pointer("/store/page/data"));

        // Reads a non-empty string out of the page's JSON.
        let field = |path: &str| -> Option<String> {
            data.and_then(|data| data.pointer(path))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        };

        // The header's capo, which the site writes as a number. A capo on no
        // fret is no capo at all, and says nothing about one the remark names.
        let capo = data
            .and_then(|data| data.pointer("/tab_view/meta/capo"))
            .and_then(|fret| match fret {
                Value::Number(fret) => fret.as_u64(),
                Value::String(fret) => fret.trim().parse().ok(),
                _ => None,
            })
            .and_then(|fret| u8::try_from(fret).ok())
            .filter(|fret| *fret > 0);

        let content = field("/tab_view/wiki_tab/content").unwrap_or_default();
        if content.is_empty() {
            eprintln!(
                "Warning: no song data found on {}. The site most likely answered \
                 with a bot check instead of the page.",
                url
            );
        }

        // The remark tabbers open with is not part of the song, but it is where
        // a capo or an alternate tuning tends to be mentioned.
        let title = field("/tab/song_name").unwrap_or_else(|| "Unknown Title".to_string());
        let (preamble, body) = split_preamble(&content);
        let notes = Preamble::read(&strip_markup(preamble), &title);

        let mut extra = Vec::new();
        if let Some(note) = notes.note {
            extra.push(("Note".to_string(), note));
        }
        if let Some(difficulty) = field("/tab/difficulty") {
            extra.push(("Difficulty".to_string(), difficulty));
        }
        if let Some(author) = field("/tab/username") {
            extra.push(("Tabber".to_string(), author));
        }
        let (strumming, undrawn) = strumming(data.and_then(|d| d.pointer("/tab_view/strummings")));
        for note in undrawn {
            extra.push(("Strumming".to_string(), note));
        }

        Song {
            title,
            artist: credited_artists(data)
                .or_else(|| field("/tab/artist_name"))
                .unwrap_or_else(|| "Unknown Artist".to_string()),
            source_website: field("/tab/tab_url").unwrap_or_else(|| url.to_string()),
            key: field("/tab/tonality_name")
                .or_else(|| field("/tab_view/meta/tonality"))
                .or_else(|| field("/tab/recording/tonality_name"))
                .or(notes.key)
                .as_deref()
                .map(shorten_minor_name),
            tempo: notes.tempo,
            meter: notes.meter,
            language: None, // Not provided by the site.
            tuning: field("/tab_view/meta/tuning/name")
                .or_else(|| field("/tab_view/meta/tuning/value"))
                .or(notes.tuning),
            // A fret the header or the remark names; else the site saying
            // there is none.
            capo: capo
                .or(notes.capo)
                .or(says_no_capo(html_content).then_some(0)),
            extra,
            strumming,
            parts: parse_body(&strip_markup(body)),
        }
    }
}

/// The strumming patterns the page draws, and a note on each one
/// `\\strum` cannot draw (`Chorus in triplets`).
///
/// Each pattern is a part's name, a note value (`denuminator`: 4, 8 or 16)
/// and the strokes, one number each (`measures`). The site's own script
/// reads the number as the stroke and a hundreds digit of 0 a down
/// stroke, 1 an up stroke and 2 none; the last digit is how: 1 plain,
/// 2 muted, 3 accented, and of the strokeless ones 1 a palm-muted strum,
/// 2 a pause and 3 a rest. `\\strum` draws `D`, `U`, `x` and `-`, so an
/// accent is a plain stroke, a muted stroke and a palm-muted strum are
/// `x`, and a pause and a rest are `-`. A quarter note is an eighth and a
/// skipped one. A pattern in triplets has no `\\strum`, so the draft
/// only says there was one; so does a pattern with a stroke the site's
/// script would not know either, or in a note value it has no name for.
///
/// The main pattern, the one a single pattern or one called "Whole Song"
/// is, goes without a label, the book printing it as "Strumming:", and
/// first, where the song spec wants it.
fn strumming(patterns: Option<&Value>) -> (Vec<Strum>, Vec<String>) {
    let mut drawn = Vec::new();
    let mut undrawn = Vec::new();
    for pattern in patterns.and_then(Value::as_array).into_iter().flatten() {
        let label = pattern
            .get("part")
            .and_then(Value::as_str)
            .unwrap_or("")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let triplets = match pattern.get("is_triplet") {
            Some(Value::Bool(set)) => *set,
            Some(Value::Number(set)) => set.as_u64() != Some(0),
            _ => false,
        };
        let unit = pattern.get("denuminator").and_then(Value::as_u64);
        let strokes = pattern
            .get("measures")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|stroke| {
                let code = stroke.get("measure").unwrap_or(stroke).as_u64()?;
                match code {
                    1 | 3 => Some('D'),
                    101 | 103 => Some('U'),
                    2 | 102 | 201 => Some('x'),
                    202 | 203 => Some('-'),
                    _ => None,
                }
            })
            .collect::<Option<String>>();
        let (pattern, sixteenths) = match (strokes, unit, triplets) {
            (Some(strokes), Some(8), false) => (strokes, false),
            (Some(strokes), Some(16), false) => (strokes, true),
            (Some(strokes), Some(4), false) => {
                (strokes.chars().flat_map(|c| [c, '-']).collect(), false)
            }
            (Some(strokes), _, _) if strokes.is_empty() => continue,
            (strokes, _, triplets) => {
                let name = if label.is_empty() {
                    "a pattern"
                } else {
                    &label
                };
                let why = match (strokes, triplets) {
                    (None, _) => "with strokes not read",
                    (_, true) => "in triplets",
                    _ => "in an unknown note value",
                };
                undrawn.push(format!("{} {}", name, why));
                continue;
            }
        };
        if pattern.is_empty() {
            continue;
        }
        drawn.push(Strum {
            label,
            pattern,
            sixteenths,
        });
    }
    let main = |label: &str| {
        matches!(
            label.to_lowercase().as_str(),
            "whole song"
                | "entire song"
                | "all"
                | "main pattern"
                | "suggested pattern"
                | "basic pattern"
        )
    };
    let only = drawn.len() == 1;
    for strum in &mut drawn {
        if only || main(&strum.label) {
            strum.label.clear();
        }
    }
    drawn.sort_by_key(|strum| !strum.label.is_empty());
    (drawn, undrawn)
}

/// Whether the page says outright that the song needs no capo. The header's
/// data leaves the capo out then, which could as well be a tab that never
/// said; but the page's schema.org summary spells it: "Capo: no capo".
fn says_no_capo(html_content: &str) -> bool {
    let document = Html::parse_document(html_content);
    let Ok(scripts) = Selector::parse(r#"script[type="application/ld+json"]"#) else {
        return false;
    };
    document.select(&scripts).any(|script| {
        let json: String = script.text().collect();
        serde_json::from_str::<Value>(&json)
            .ok()
            .and_then(|v| v.get("text").and_then(Value::as_str).map(str::to_lowercase))
            .is_some_and(|text| text.contains("capo: no capo"))
    })
}

/// Everyone the song is credited to, as the site prints them above the sheet.
///
/// `tab.artist_name` names one artist only — whoever's page the tab is filed
/// under — so a song written or sung by several lost all but the first of
/// them. The header lists them all. Each entry carries the separator the
/// site prints in front of it ("A, B & C"), but the songbook lists the
/// artists of a song one way, `by={A, B, C}`, and ZubuvZpevnikar splits
/// the credit at those commas to offer the folders it may go in (the main
/// artist's, or a duo's), so they are joined with commas whatever the site
/// prints.
fn credited_artists(data: Option<&Value>) -> Option<String> {
    const PATHS: [&str; 2] = ["/headerMeta/artists", "/tab_view/headerMeta/artists"];

    let artists = PATHS
        .iter()
        .find_map(|path| data?.pointer(path)?.as_array())?;

    let mut credit = String::new();
    for artist in artists {
        let name = artist
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty());
        let Some(name) = name else { continue };

        if !credit.is_empty() {
            credit.push_str(", ");
        }
        credit.push_str(name);
    }

    (!credit.is_empty()).then_some(credit)
}

/// Pulls the JSON the page keeps in the `data-content` attribute of its
/// `js-store` div. The attribute is HTML-escaped; the HTML parser hands it
/// back unescaped.
fn extract_store(html_content: &str) -> Option<Value> {
    let document = Html::parse_document(html_content);
    let store_sel = Selector::parse("div.js-store").ok()?;
    let raw = document
        .select(&store_sel)
        .next()?
        .value()
        .attr("data-content")?;
    serde_json::from_str(raw).ok()
}

/// Drops the site's zero-width markers. They take up no column when the page
/// is rendered, so removing them keeps the chords above the right syllables.
fn strip_markup(content: &str) -> String {
    const TAGS: [&str; 4] = ["[tab]", "[/tab]", "[ch]", "[/ch]"];

    let mut stripped = content.replace("\r\n", "\n").replace('\r', "\n");
    for tag in TAGS {
        stripped = stripped.replace(tag, "");
    }
    stripped
}

/// Splits the tabber's opening remark off the song. The song starts at the
/// first line that carries a chord, opens a `[tab]` block or names a section;
/// a sheet with no markup at all is taken to be song from the first line.
fn split_preamble(content: &str) -> (&str, &str) {
    let mut offset = 0;

    for line in content.split_inclusive('\n') {
        let trimmed = line.trim();
        let starts_the_song = trimmed.contains("[ch]")
            || trimmed.starts_with("[tab]")
            || (trimmed.starts_with('[') && trimmed.ends_with(']'));

        if starts_the_song {
            return (&content[..offset], &content[offset..]);
        }
        offset += line.len();
    }

    ("", content)
}

/// The free text above the song — usually a remark from whoever tabbed it,
/// sometimes a `Capo: 2nd fret` or `Tuning: Drop D` line.
#[derive(Default)]
struct Preamble {
    key: Option<String>,
    tempo: Option<String>,
    meter: Option<String>,
    tuning: Option<String>,
    capo: Option<u8>,
    note: Option<String>,
}

impl Preamble {
    fn read(text: &str, title: &str) -> Self {
        let mut preamble = Preamble::default();
        let mut remark: Vec<&str> = Vec::new();

        for line in text.lines() {
            let line = line.trim();
            // The title and the rule under it are a heading, not a remark.
            if line.is_empty() || line.eq_ignore_ascii_case(title) || is_rule(line) {
                continue;
            }

            if let Some((label, value)) = labelled(line) {
                match label.as_str() {
                    "capo" => preamble.capo = leading_number(value),
                    "tuning" => preamble.tuning = Some(value.to_string()),
                    "tempo" | "bpm" => preamble.tempo = Some(value.to_string()),
                    "time" | "time signature" | "meter" => preamble.meter = meter_of(value),
                    _ => preamble.key = Some(value.to_string()),
                }
                continue;
            }

            // "Capo 2nd fret" — the one label tabs regularly write without a colon.
            if let Some(capo) = line
                .to_lowercase()
                .strip_prefix("capo")
                .and_then(leading_number)
            {
                preamble.capo = Some(capo);
                continue;
            }

            remark.push(line);
        }

        preamble.note = (!remark.is_empty()).then(|| remark.join(" "));
        preamble
    }
}

/// A row of `===` or `---` underlining the title above it.
fn is_rule(line: &str) -> bool {
    line.len() >= 3 && line.chars().all(|c| matches!(c, '=' | '-' | '_' | '~'))
}

/// Reads a `Capo: 2nd fret` line as a `(label, value)` pair, ignoring labels
/// the song model has no room for.
fn labelled(line: &str) -> Option<(String, &str)> {
    const LABELS: [&str; 9] = [
        "capo",
        "tuning",
        "key",
        "tonality",
        "tempo",
        "bpm",
        "time",
        "time signature",
        "meter",
    ];

    let (head, value) = line.split_once(':')?;
    let label = head.trim().to_lowercase();
    LABELS
        .contains(&label.as_str())
        .then(|| (label, value.trim()))
}

/// Pulls the fret out of "2nd fret", "on the 3rd fret" or plain "2".
fn leading_number(value: &str) -> Option<u8> {
    value
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Line, PartType};

    /// Wraps a sheet in the page the site would serve it in, JSON blob and
    /// all, `meta` standing for the header the site prints above the sheet.
    fn page_with(content: &str, meta: Value) -> String {
        page_of(serde_json::json!({
            "tab": {
                    "song_name": "A Song",
                    "artist_name": "A Band",
                    "tonality_name": "Em",
                    "difficulty": "novice",
                    "username": "somebody",
            },
            "tab_view": { "wiki_tab": { "content": content }, "meta": meta },
        }))
    }

    /// Wraps the page's JSON the way the site ships it: escaped into the
    /// `data-content` attribute of its store div.
    fn page_of(data: Value) -> String {
        let store = serde_json::json!({ "store": { "page": { "data": data } } }).to_string();

        format!(
            "<html><body><div class=\"js-store\" data-content=\"{}\"></div></body></html>",
            store.replace('&', "&amp;").replace('"', "&quot;")
        )
    }

    /// A page whose header says nothing, leaving the sheet to speak for itself.
    fn page(content: &str) -> String {
        page_with(content, Value::Null)
    }

    fn parse(content: &str) -> Song {
        parse_page(&page(content))
    }

    fn parse_page(page: &str) -> Song {
        UltimateGuitarComParser.parse(
            "https://tabs.ultimate-guitar.com/tab/a-band/a-song-chords-1",
            page,
        )
    }

    /// The chords of a line, each with the column it was placed in.
    fn chords(line: &Line) -> Vec<(String, usize)> {
        line.chords
            .iter()
            .map(|placed| {
                let mut name = placed.chord.root.clone();
                if let Some(modifier) = &placed.chord.modifier {
                    name.push_str(modifier);
                }
                if let Some(bass) = &placed.chord.bass {
                    name.push('/');
                    name.push_str(bass);
                }
                (name, placed.position)
            })
            .collect()
    }

    #[test]
    fn reads_the_song_out_of_the_page_json() {
        let song = parse("[Verse 1]\r\n[tab][ch]Em[/ch]\r\nthe wind knows my name[/tab]");

        assert_eq!(song.title, "A Song");
        assert_eq!(song.artist, "A Band");
        assert_eq!(song.key.as_deref(), Some("Em"));
        assert!(
            song.extra
                .contains(&("Difficulty".to_string(), "novice".to_string()))
        );
    }

    #[test]
    fn stripping_the_markup_leaves_the_chords_in_their_columns() {
        let song = parse(
            "[Verse 1]\r\n[tab][ch]Em[/ch]      [ch]D/F#[/ch]\r\nthe wind knows my name[/tab]",
        );

        let line = &song.parts[0].lines[0];
        assert_eq!(line.lyrics, "the wind knows my name");
        assert_eq!(
            chords(line),
            [("Em".to_string(), 0), ("D/F#".to_string(), 8)]
        );
    }

    #[test]
    fn section_markers_name_the_parts() {
        let song = parse(
            "[Intro]\r\n[tab][ch]Em[/ch] [ch]D[/ch][/tab]\r\n\r\n\
             [Chorus]\r\n[tab][ch]C[/ch]\r\nand away we go[/tab]",
        );

        assert!(matches!(song.parts[0].part_type, PartType::Intro));
        assert!(matches!(song.parts[1].part_type, PartType::Chorus));
    }

    #[test]
    fn the_opening_remark_is_kept_out_of_the_song() {
        let song = parse(
            "Capo: 2nd fret\r\nTuning: Drop D\r\nPlay it gently.\r\n\r\n\
             [Chorus]\r\n[tab][ch]C[/ch]\r\nand away we go[/tab]",
        );

        assert_eq!(song.capo, Some(2));
        assert_eq!(song.tuning.as_deref(), Some("Drop D"));
        assert_eq!(
            song.extra.first(),
            Some(&("Note".to_string(), "Play it gently.".to_string()))
        );
        // The remark is not a verse of its own.
        assert_eq!(song.parts.len(), 1);
        assert_eq!(song.parts[0].lines[0].lyrics, "and away we go");
    }

    #[test]
    fn a_capo_written_without_a_colon_is_still_read() {
        let song = parse("Capo 3rd fret\r\n\r\n[Verse]\r\n[tab][ch]C[/ch]\r\nand away we go[/tab]");

        assert_eq!(song.capo, Some(3));
        assert!(song.extra.iter().all(|(label, _)| label != "Note"));
    }

    /// The fret the capo is on is a field of the page, not a line of the
    /// sheet: a tab that never mentions it in its remark is still played with
    /// the capo the site prints above it.
    #[test]
    fn the_capo_is_read_out_of_the_header_the_site_prints() {
        let song = parse_page(&page_with(
            "[Verse]\r\n[tab][ch]C[/ch]\r\nand away we go[/tab]",
            serde_json::json!({
                "capo": 2,
                "tuning": { "name": "Drop D", "value": "D A D G B E" },
            }),
        ));

        assert_eq!(song.capo, Some(2));
        assert_eq!(song.tuning.as_deref(), Some("Drop D"));
    }

    /// A capo on no fret is the site saying there is none — which leaves the
    /// remark to be read, rather than standing in its way.
    #[test]
    fn a_capo_on_no_fret_is_no_capo() {
        let song = parse_page(&page_with(
            "Capo 3rd fret\r\n\r\n[Verse]\r\n[tab][ch]C[/ch]\r\nand away we go[/tab]",
            serde_json::json!({ "capo": 0 }),
        ));

        assert_eq!(song.capo, Some(3));
    }

    /// The header's data leaves the capo out when there is none; the page's
    /// schema.org summary says so outright, and only then is it no capo
    /// rather than unknown.
    #[test]
    fn no_capo_is_read_from_the_summary() {
        let summary = r#"<script type="application/ld+json">{"@type": "MusicComposition", "text": "Difficulty: Intermediate Tuning: Eb Ab Db Gb Bb Eb Key: D#m Capo: no capo"}</script>"#;
        let with = page("[Verse]\r\n[tab][ch]C[/ch]\r\nand away we go[/tab]")
            .replace("<body>", &format!("<head>{summary}</head><body>"));
        assert_eq!(parse_page(&with).capo, Some(0));

        let without = page("[Verse]\r\n[tab][ch]C[/ch]\r\nand away we go[/tab]");
        assert_eq!(parse_page(&without).capo, None);
    }

    /// "N.C." names no chord to play, and the site wraps it in `[ch]` like any
    /// other. Read as lyrics, it would have pushed the line it stands on into
    /// the song as a line of its own.
    #[test]
    fn the_no_chord_mark_is_read_as_a_chord() {
        let song =
            parse("[Verse]\r\n[tab][ch]N.C.[/ch]     [ch]Em[/ch]\r\nthe wind knows my name[/tab]");

        let line = &song.parts[0].lines[0];
        assert_eq!(line.lyrics, "the wind knows my name");
        assert_eq!(
            chords(line),
            [("N.C.".to_string(), 0), ("Em".to_string(), 9)]
        );
    }

    /// A song can be credited to more than one artist, and the tab is filed
    /// under the first of them alone — so `artist_name` named only him, while
    /// the site's own header prints the whole credit.
    #[test]
    fn a_song_is_credited_to_every_artist_the_header_names() {
        let song = parse_page(&page_of(serde_json::json!({
            "headerMeta": { "artists": [
                { "separator": ", ", "name": "Glen Hansard" },
                { "separator": " & ", "name": "Mark\u{e9}ta Irglov\u{e1}" },
            ]},
            "tab": { "song_name": "Falling Slowly", "artist_name": "Glen Hansard" },
            "tab_view": { "wiki_tab": { "content": "[Verse]\r\n[tab][ch]C[/ch]\r\nand away we go[/tab]" } },
        })));

        assert_eq!(song.artist, "Glen Hansard, Mark\u{e9}ta Irglov\u{e1}");
    }

    /// Each artist carries the separator the site prints in front of them,
    /// but the songbook lists artists with commas alone, which is where the
    /// app splits the credit into the folders it offers.
    #[test]
    fn the_artists_are_listed_with_commas_whatever_the_site_prints() {
        let song = parse_page(&page_of(serde_json::json!({
            "headerMeta": { "artists": [
                { "separator": ", ", "name": "One" },
                { "separator": ", ", "name": "Two" },
                { "separator": " & ", "name": "Three" },
            ]},
            "tab": { "song_name": "A Song" },
            "tab_view": { "wiki_tab": { "content": "[Verse]\r\n[tab][ch]C[/ch]\r\nand away we go[/tab]" } },
        })));

        assert_eq!(song.artist, "One, Two, Three");
    }

    /// A page that prints no header of its own still has the artist its tab is
    /// filed under.
    #[test]
    fn the_artist_the_tab_is_filed_under_stands_in_for_a_missing_header() {
        let song = parse("[Verse]\r\n[tab][ch]C[/ch]\r\nand away we go[/tab]");

        assert_eq!(song.artist, "A Band");
    }

    #[test]
    fn a_page_carrying_no_song_still_parses() {
        let song =
            UltimateGuitarComParser.parse("https://tabs.ultimate-guitar.com/", "<html></html>");

        assert_eq!(song.title, "Unknown Title");
        assert!(song.parts.is_empty());
    }

    /// A page with these strumming patterns, as the site stores them.
    fn strummed(patterns: Value) -> Song {
        parse_page(&page_of(serde_json::json!({
            "tab": { "song_name": "A Song", "artist_name": "A Band" },
            "tab_view": {
                "wiki_tab": { "content": "[Verse]\r\n[tab][ch]C[/ch]\r\nand away we go[/tab]" },
                "strummings": patterns,
            },
        })))
    }

    fn strokes(codes: &[u64]) -> Value {
        codes
            .iter()
            .map(|code| serde_json::json!({ "measure": code }))
            .collect()
    }

    #[test]
    fn the_strumming_patterns_are_read_stroke_by_stroke() {
        let song = strummed(serde_json::json!([
            { "part": "Verse", "denuminator": 8, "is_triplet": 0,
              "measures": strokes(&[1, 202, 3, 101, 203, 103, 2, 102]) },
            { "part": " Chorus\n", "denuminator": 16, "is_triplet": 0,
              "measures": strokes(&[1, 201, 202, 101]) },
            { "part": "Bridge", "denuminator": 4, "is_triplet": false,
              "measures": [1, 101] },
        ]));
        let read: Vec<_> = song
            .strumming
            .iter()
            .map(|s| (s.label.as_str(), s.pattern.as_str(), s.sixteenths))
            .collect();
        assert_eq!(
            read,
            [
                // An accent is a plain stroke, a muted one a chuck, a pause
                // and a rest are both a stroke left out.
                ("Verse", "D-DU-Uxx", false),
                ("Chorus", "Dx-U", true),
                // Quarter notes are eighths with a skip after each.
                ("Bridge", "D-U-", false),
            ]
        );
    }

    #[test]
    fn the_main_strumming_pattern_goes_first_and_unlabelled() {
        let song = strummed(serde_json::json!([
            { "part": "Chorus", "denuminator": 8, "is_triplet": 0, "measures": strokes(&[1, 101]) },
            { "part": "Whole Song", "denuminator": 8, "is_triplet": 0, "measures": strokes(&[1, 202]) },
        ]));
        let labels: Vec<_> = song.strumming.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["", "Chorus"]);

        // A pattern on its own is the main one, whatever the site calls it.
        let song = strummed(serde_json::json!([
            { "part": "Verse", "denuminator": 8, "is_triplet": 0, "measures": strokes(&[1, 101]) },
        ]));
        assert_eq!(song.strumming[0].label, "");
    }

    #[test]
    fn a_strumming_pattern_no_strum_can_draw_is_only_mentioned() {
        let song = strummed(serde_json::json!([
            { "part": "Verse", "denuminator": 8, "is_triplet": 1, "measures": strokes(&[1, 202, 101]) },
            { "part": "", "denuminator": 8, "is_triplet": 0, "measures": strokes(&[1, 999]) },
        ]));
        assert!(song.strumming.is_empty());
        let notes: Vec<_> = song
            .extra
            .iter()
            .filter(|(label, _)| label == "Strumming")
            .map(|(_, note)| note.as_str())
            .collect();
        assert_eq!(
            notes,
            ["Verse in triplets", "a pattern with strokes not read"]
        );
    }
}

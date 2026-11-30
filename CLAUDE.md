# chords_converter

Fetches chord sheets from the web (or reads text / saved pages) and writes them
as songs for the songbook in `../ZubuvZpevnik`. A converted song is a **draft**:
it always gets edited by hand before it goes into `songs/chords/`. This file
says what the finished song looks like, so the LaTeX printer can get as close
as it can and the hand edits can finish the job.

The macro reference is `../ZubuvZpevnik/zubuvzpevnik/README.md`; look things up
there rather than guessing. The website generator in `../ZubuvZpevnikWeb`
re-implements the macros, so a new macro is a change in both places.

The first half of this file is about the converter (the Rust code here). The
second half, from "Where a song goes" on, is the spec for the finished song.

## The converter

```bash
cargo build && cargo test          # unit tests live in-module, #[cfg(test)]
cargo clippy && cargo fmt
cargo run -- <url|file.html|file.txt|-> [latex|text|debug]
                                   # writes out/<format>/<Artist>/<Title>.<ext>
```

**The version in `Cargo.toml` is part of the interface.** ZubuvZpevnikar
runs this tool (as a git submodule, built next to the app) and checks
`chords_converter --version` against a minimum. Raise the minor version
(`0.13.0` → `0.14.0`) in the same commit as any change to the command line,
the exit codes, the `Saving output to:` lines or the `shrink --json`
format, and tell the UI (a note in its `docs/`).

**What the app reads from the output is part of the interface too**, and
keeps its wording unless the version goes up with it:

- on stderr, the phrases it tells failures apart by: `bot check`,
  `Parser Error: No parser available`, `the request failed`,
  `the site answered <status>`, `Input Error:`, `Failed to read file`,
  `Failed to create file`, `Failed to write to file`,
  `Warning: no song found on`, `Warning: no song data found on`; and the
  lines it shows the user (`Warning: …`) or drops (`Retrying (…`);
- the `<file>:<line>: <description>` lines `tidy`, `apply` and
  `shrink --apply` report each change with;
- the first line of `--version`, `chords_converter X.Y.Z`;
- the default output path `out/latex/<Artist>/<Title>.tex`, and that a
  page with no song on it gives `UnknownArtist/UnknownTitle`;
- that `tidy -o -` and `apply -o -` print a whole song, `\endsong` included;
- the `--json` shapes, pinned by `the_json_listing_keeps_its_shape` and
  `the_fit_json_keeps_its_shape` in `main.rs`: a change there fails the
  test, which is the reminder to bump.

`out/` and `target/` are gitignored. `README.md` is the user-facing manual
(sites, text input format, bot checks). Keep it in step with the code.

### How it is built

- **`src/models.rs`**: `Song` → `Part` (`PartType`) → `Line` (lyrics +
  `PlacedChord`s at a character column) → `Chord` (root, modifier, bass).
  "N.C." is a chord of its own (`NO_CHORD`, `Chord::is_no_chord`), so it keeps
  its column. Metadata the model has no field for goes to `Song::extra`.
- **`src/parsers/`**: every site is "chords over lyrics" underneath. A site
  parser only undoes its site's markup, brackets or JSON, rebuilds the plain
  sheet and hands it to **`parsers/text.rs`**. That is where chords, sections,
  markers, tablature and the header are read. Fix reading problems there, so
  every site gains from the fix.
  - `get_parser` picks the parser by URL; `sniff_parser` recognises a page
    saved from a browser by its markup; `source_url` recovers the page's
    address from `canonical`/`og:url`.
  - Adding a site means a new module, an entry in **both** `get_parser` and
    `sniff_parser`, and a row in the README site table (the `add-site` skill).
- **`src/printers/`**: `get_printer` registry. `latex.rs` is the one that
  matters. `text.rs` is the inverse of `parsers/text.rs`, so text output read
  back in must give the same song (a good test invariant).
- **`src/main.rs`**: fetching (browser-like headers, cookie jar, retries,
  bot-check detection, `CHORDS_COOKIE` / `CHORDS_USER_AGENT`), file/stdin
  input, and choosing the output path.

### Rules for the code

- **Web content is untrusted.** Chord names reach LaTeX unescaped inside
  `\[...]`, and a build may run with `-shell-escape`. Every chord goes through
  `chord_safe`, everything set into a `%` comment goes through `one_line`, and
  lyrics go through `escape`. Any new path from page text to output has to be
  sanitised the same way, with a test that a hostile string can't escape.
- A chord keeps the **column** it was written in through every
  transformation (renaming `Emi`→`Em`, blanking markers, dedenting), because
  the column is the syllable it is sung on.
- Doc comments and the README explain *why*, in full sentences (look at
  `parsers/mod.rs`, `printers/latex.rs`). Write new ones the same way.
- Each behaviour change gets a unit test next to the code, built from a
  small hand-written snippet. Don't commit whole scraped pages.
- A change to what the LaTeX printer emits is checked against the songbook
  (the `printer-gap` skill), not just against unit tests.

### How the converter improves

About 80 finished songs in `../ZubuvZpevnik/songs/chords/` name a supported
site in `src=`. Each one is a target: convert the `src`, diff the draft
against the finished song, and every difference the printer could have made
itself is work for the converter. The section **"Printer output vs. the
finished song"** below is the roadmap. When a gap closes, delete or narrow its
bullet in the same change. Some differences need human judgement and are not
printer work: `met`/`tem` looked up on the web, fixing a site's wrong chords
or typos, choosing `\chordsoff` placement, fitting A5.

Project tooling in `.claude/`:

| | |
|---|---|
| skill `convert-song` | URL or saved page → draft → finished song in the songbook, checked |
| skill `printer-gap` | diff drafts against finished songbook songs, rank the gaps the printer could close |
| skill `add-site` | support a new chord site |
| agent `song-reviewer` | independent review of a `.tex` song against this file and the check scripts |
| agent `metadata-researcher` | look up meter, tempo, key and language on the web |

## Where a song goes

`../ZubuvZpevnik/songs/chords/<Artist>/<Title>.tex`: CamelCase, no diacritics,
no spaces (`KarelKryl/BratrickuZavirejVratka.tex`). It is `\input` from a
project file under `projects/`. One song per file.

A song credited to several artists lists them all in `by`, separated by
commas alone (`by={Nick Cave, Kylie Minogue}`), and goes in one folder: the
main artist's (`NickCave/`, and `AgFlek/` for `by={Vlasta Redl, AG\ Flek}`),
or the folder a duo has of its own, the surnames together
(`SuchySlitr/` for `by={Jiří Suchý, Jiří Šlitr}`, `VoskovecWerich/`). The
converter writes the commas; ZubuvZpevnikar asks which folder on import.

## The prelude

```latex
\beginsong{She's Always A Woman}[
    by={Billy Joel},
    tun={Standard},
    tem={173},
    met={3/4},
    cap={3},
    lang={english},
    key={E\flt},
    src={https://...},
    pap={a4,a5},
    chr={
        \gtab{F\shrp dim7}{2:(123131):123141}
    },
    str={
        \strum{}{D-DU-UDU},
        \strum{R}{DUDUDUDU},
    },
]
```

- **The keys come in this order**: what the large book prints first, in
  the order it prints it (`by` beside the title; `ori`, `tun`, `tem` in
  the box at the top right; `met` and `cap` at the start of the song),
  then what prints nothing (`lang`, `key`, `tags`, `src`, any other key,
  `pap`), and `chr` and then `str` last, since they run over several
  lines (the box prints the strumming patterns under the chord
  diagrams). A key commented out keeps its place. The printer writes this
  order and `tidy` restores it (`prelude_rank` in `src/tex/mod.rs`).
- **`str`** holds the strumming patterns, one `\strum{label}{pattern}` a
  line, the main one first with an empty label (it prints
  **Strumming:**), a label without its colon. A pattern is a whole number
  of bars of `met` (8 strokes in 4/4, `\strum[16]` for sixteenths). The
  converter fills it from Ultimate Guitar (`Song::strumming`), and from a
  text file's `Strumming:` lines; elsewhere it is written by hand.
- **`lang`** is always set (`czech`, `slovak`, `english`, …). It picks the
  hyphenation and the chord naming: Czech and Slovak songs use **H** for B
  natural and **B** for B flat, everything else uses English names.
- **`met`** goes on every song, looked up from sources on the web, never
  derived from the tab itself. Use one meter for the whole song wherever one
  fits (a 4/4 song with odd 2/4 bars is `met={2/4}`). Only a song no single
  meter can carry gets `\meter{n}{d}` in the body, and then no `met` key at all.
- **`cap`**, same rule: a capo that moves mid-song has no `cap` key, and
  every `\capo{n}` stays in the body.
- **Chords are the shapes you finger.** If the source wrote the sounding
  chords for a capo song, add `\transpose{-n}` after the prelude rather than
  rewriting every chord.
- **`key`** is the key the song *sounds* in (fingered shapes + capo +
  `\transpose` + a uniform detuning), spelled in the song's language (`Hm` in
  Czech, `Bm` in English), with `\flt`/`\shrp` (`key={A\flt m}`), never a bare
  `b`, `♭` or `\flat`. The space after `\flt` ends the control word: it is
  required before a letter (`\flt m`) and harmless before `}`. A song in two keys is
  `key={A\rightarrow Hm}`. `scripts/checkkeys.py` checks it.
- **`pap`** is measured, never written by hand:
  `scripts/checkpaper.py --measure a4 --write` and `--measure a5 --write`.
- A key the converter could not fill stays commented out (`% cap={},`) so it
  is easy to spot.

## Lines and chords

- **One source line is one printed line**, and every line of a song has the same
  musical length (all 4 bars, or all 2). Sites often split a phrase in two; join
  them back. Never break just the one line that is too wide.
- **Indent** part content by 4 spaces (`latexindent -l latexindent.yaml` in the
  songbook does it, and so does this tool's `tidy`; it is rendering-neutral).
- **`\[X]`** goes immediately before the syllable the chord falls on.
  Sharp is `#`, flat is `&` (`\[F#m]`, `\[B&]`). Trailing chords after the last
  word are separated by single spaces, from the word too: `word \[E&sus4] \[E&]`.
- **No chord** is `\[\nochord]`, never `\[N.C.]` (its C would be transposed).
- **No `{…}` groups and no `~` to hold words under a chord.** Multiword chords
  are the package default: a wide chord hangs over the following words by
  itself. Do not emit `\MultiwordChords` either; it is the default now.
  `\SinglewordChords` exists only for a song that was measured to look worse
  with multiword chords.
- **`~` is only for Czech/Slovak typography:** after one-letter prepositions
  and conjunctions (`v~lese`, `a~když`, `s~tebou`) and the user's own
  preposition ties (`na~`, `do~`, `za~`, …). Never in English songs.
  `tidy` ties the one-letter ones (`a i k o s u v z`), before a chord too
  (`v~\[G]lese`).
- Braces that *are* needed stay: `\[Am]{\multivoice{main}{second}}` puts a
  chord over a two-voice span.

## Song parts

| Part | When |
|---|---|
| `\beginverse … \endverse` | numbered verse |
| `\beginverse* … \endverse` | unnumbered verse-like line (e.g. a tag line) |
| `\beginchorus … \endchorus` | chorus, printed `R:` |
| `\beginprechorus` / `\beginbridge` | `P:` / `*` |
| `\beginintro` / `\beginoutro` | intro/outro **that has lyrics** |
| `\begininstrumental … \endinstrumental` | **anything with chords and no lyrics** |

**Chords-only passages become instrumentals.** An intro, outro, interlude or
solo that is just chords is a `\begininstrumental`, never a verse or an outro
of chord names. It is written in bars, one fixed-width box per slot:

```latex
\begininstrumental
    | \[E&]\[] | \[E&sus4]\[] | \[E&]\[] | \[B&]\[] |
    | \[Cm]\[] | \[\%]\[] | \[A&maj7]\[] | \[B&]\[] | \rep{2}
\endinstrumental
```

`\[]` is an empty slot that keeps the rhythm, `\[\%]` repeats the previous bar,
and the bars of a passage usually have the same number of slots (two per bar
is the common choice). Name parts by what they are in the song, not by the
site's label: the refrain of She's Always A Woman came from the site as a
"bridge".

## Repeats: write things once

- **A chorus that comes back is never retyped and never commented out.**
  `\insertchorus` reprints it whole; `\insertchorus*` prints the one-line
  reminder `R: first line...` (chords off, trailing punctuation dropped, `...`
  added). A following `\rep{n}` joins the reminder line: `\insertchorus* \rep{2}`.
  A chorus sung again with a line or two more (its last line twice, a tag)
  is still reprinted, the extra lines after it as `\plus{line}`, chords
  and all, on lines of their own: `\insertchorus` (or `\insertchorus*`)
  then `\plus{…}`. `tidy` writes it. The other way round, a line only the
  first chorus sings is its own `\plus{…}` line, the last in the part: it
  prints there, marked +, and no repeat prints it.
- **A chorus sung again in full without chords** (a one-line chorus has
  nothing to shorten) is `\insertchorus[][\chordsoff]`, not a
  `\beginchorus\chordsoff` copy. The second bracket runs before the chorus's
  own text; the first stays empty for the latest chorus (`[2]` for chorus 2).
  `\insertchorus*[][\chordson]` is the reminder with its chords, and
  `\insertchorus*[][\rolesoff]` the reminder without the `\role` label.
  Labels stay by default; `\rolesoff` is for a two-voice label
  (`\role{Ty}{Arjen}`), which the one-voice reminder would cut to `Ty`.
- **Two different choruses** are numbered: `\beginchorus[1]`,
  `\beginchorus[2]`, repeated by `\insertchorus*[1]`. They print `R1:`/`R2:`.
  A chorus that comes back with new words is still the same chorus: no number.
- Every `\beginchorus` becomes "the latest chorus", even a hand-written
  partial one, so an `\insertchorus*` after it repeats *that*.
- A repeated line is `\lrep~… \rrep`, a repeated part or line ends with `\rep{n}`.
- A verse that repeats the first verse's progression keeps its `\[chords]` in
  the source but hides them: `\beginverse\chordsoff` (hidden everywhere) or
  `\beginverse\chordsoffonsmallpage` (hidden only on A5). **The first verse
  always shows its chords.** Spread the chorded verses evenly, so every plain
  verse has a chorded one next to it. Only when nothing else makes the song
  fit may more go plain, down to chords on the first of each part alone
  (poor, but not a last resort; that is the smaller type alone). Both
  switches also work mid-part, on a line of their own (`\chordson` turns
  chords back on).
- **Setup for a whole part goes on its opening line**, right after
  `\beginverse` (or `\beginchorus[2]`, …): `\chordsoff`,
  `\chordsoffonsmallpage`, `\memorize`, `\replay`, `\usechords{…}`,
  `\copychords{…}`, `\transpose{n}`, `\smalleronsmallpage`,
  `\multivoiceoff`. On a line of its own a switch means one in the middle
  of the part. `\iflargepaper` and `\textnote` are not setup.
- `^` replays the chords memorised from the previous part of the same type
  (each part type has its own memory); `\usechords{verse}` borrows another
  type's.

## Two voices and labels

A backing or second vocal line is `\multivoice{main}{second}` and stays a second
voice: never split it into its own lyric line, even to make a song fit.
`\role{Name}` labels who sings a line.

## Fitting the page (A5)

Most songs need nothing. For one that overflows A5, use these levers in order,
the ones that keep the song most readable first:

1. joining lines in pairs, every two lines of a part into one, but only if
   *every* part of that kind can be joined the same way and the longer lines
   still fit the A5 column (it keeps every word and chord where it is sung);
   an odd last line stays alone when every part has as many lines;
2. `\insertchorus*` for a chorus sung again (a glance back to the chorus;
   on A5 alone, a full `\insertchorus` becomes
   `\iflargepaper\insertchorus\else\insertchorus*\fi`), then
   `\chordsoffonsmallpage` on parts that reprint chords already shown
   (chords read from elsewhere, line after line), on the parts nearest
   below a part showing the same chords (the second of two verses in a row
   rather than the first after a chorus), later parts first; before that,
   a part whose lines repeat the chords of its first lines hides them
   after those, the switch on a line of its own; on A4, the
   second voice printed inline (`\iflargepaper\multivoiceinline\fi`,
   A5 drops it anyway) where no line gets too wide; on A5, the strumming
   patterns hidden (`\strummingoffonsmallpage` before the first part, a
   row saved for each), after a chorus reminder and before any chords;
3. `\smalleronsmallpage` (bare form only, 8 pt; anything smaller is too small
   to play from).

When a line has to be shortened, comment the tail out instead of deleting it.
Commented-out lines in songs are intentional and stay.

## Printer output vs. the finished song

What the LaTeX printer does not do yet, and so what the hand edit still has to
(the diff between `out/latex/BillyJoel/SheSAlwaysAWoman.tex` and the song in the
songbook shows all of it):

- chord-only parts keep the bars the source drew; a row drawn without bar
  lines comes out as slots with no bars (`\[Em]\[G]\[C]\[D]`), and the bar
  lines, which the page doesn't give, are the hand edit's;
- lines are as short as the site split them, not joined into whole phrases;
- repeated choruses are printed in full (`--tidy` makes an identical one
  `\insertchorus`), and repeated verses keep their chords. `\insertchorus*`
  and `\chordsoff` are a person's decision, which `shrink` proposes
  (`shrink --apply` takes them one by one until the song fits, for a
  person to review);
- without `--tidy`, chords sit where the site put them, often a letter inside
  the syllable (`D\[E]o` for `\[E]Do`);
- `met`, `cap`, `key` are left commented out when the site did not give them,
  and so is `lang` everywhere but on akordy.kytary.cz.

The plan for closing these is `docs/PLAN.md`: the printer does what is always
right (tier 1), `--tidy`/`tidy` makes the safe rewrites (tier 2), and
`shrink`/`apply` propose the changes a person decides on (tier 3).

## Checking a song

From `../ZubuvZpevnik`:

```bash
scripts/checksongs.py songs/chords/Artist/Song.tex   # metadata and syntax
scripts/checkkeys.py songs/chords/Artist/Song.tex    # silent when key= matches the chords
scripts/checkpaper.py --measure a5 --write songs/chords/Artist/Song.tex
projects/velkyzpevnik/build.sh                       # a real build (-halt-on-error)
```

For changes that should not alter the output (cleanups, reformatting), compare
the rendered pages before and after, not the sources.

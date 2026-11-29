# Plan: songbook formatting

The converter produces songs closer to what goes into the songbook, and helps
make them fit a page. The ZubuvZpevnikar app (Zpěvníkář) drives it as a subprocess. The
converter owns this logic, and the UI only shows and applies results. The UI's
own `docs/PLAN.md` items for chorus `\chordsoff`, fit-to-page and `lang`
detection move here. The UI session updates its plan; this repo doesn't edit
the UI.

## Three tiers (decided with the user, 2026-11-07)

| Tier | What | Changes the PDF? | How it runs |
|---|---|---|---|
| **1. Always** | the printer's own output: `\enquote`, chord-only parts as instrumentals in bars, single spaces between trailing chords, 4-space indent, `lang` when known | it *is* the draft | every conversion |
| **2. Tidy** | automatic fixes behind a switch: an identical repeated chorus → `\insertchorus`, chords moved to the start of their syllable | `\insertchorus` no; syllables slightly | `convert --tidy`, and `tidy <song.tex>` |
| **3. Edit** | changes to what is printed: fit a page, shorten choruses, chords off | yes | separate commands only; proposals the user accepts or rejects |

**`\insertchorus` in tier 2 must be rendering-neutral.** It only fires when
the result typesets the same: a chorus repeated **exactly** (same lyrics, same
chords, ignoring whitespace). A near-identical one (Forever And One: `Ill`/`I'll`, one extra
chord) is a tier-3 proposal instead, because accepting it changes what is
printed. Checked by building before/after and comparing pages (CLAUDE.md:
"compare the rendered pages, not the sources").

**Tiers 2 and 3 edit text, not a model.** They work on an existing `.tex`,
which may have been edited by hand, so they scan it and replace byte spans.
Everything they don't touch stays byte-identical, and the song is never
printed again. `convert --tidy` prints the draft (tier 1), then runs the same
tidy code over the text, so there is one implementation.

## Command line

The UI runs `chords_converter <source> latex` and reads `Saving output to:
out/latex/<Artist>/<Title>.tex` (`ZubuvZpevnikar/core/src/songimport.cpp`).
That form keeps working. Its output changes only through tier-1 improvements.

```
chords_converter convert <source> [--format latex] [--tidy] [-o FILE|-]
chords_converter tidy    <song.tex> [-o FILE|-]               # tier 2, applies all
chords_converter shrink <song.tex> [--fit a4|a5] [--kinds …] [--measure --songbook DIR] [--json]
chords_converter apply   <song.tex> --id ID… [-o FILE|-]      # tier 3, chosen proposals
```

- `shrink --json`: `{proposals: [{id, kind, description, gain_lines,
  edits: [{start, end, replacement}]}], measured?: {a4: pages, a5: pages}}`.
  Offsets are UTF-8 bytes of the file, and one proposal is one undo step in
  the UI. Ids are stable for the same text, so `apply --id` can follow
  `shrink`. The first proposal is the recommended next step.
- A failed write exits non-zero (today it exits 0).

## Fitting (tier 3), in two stages

1. **A4** with edits that act on every paper size (if A4 overflows, A5 does
   too): `\insertchorus*` for a repeated chorus, `\chordsoff` on verses
   repeating verse 1's chords (verse 1 keeps them, chorded verses spread
   evenly), near-identical chorus → `\insertchorus`.
2. Once A4 fits, edits **for small paper only** until A5 fits:
   `\chordsoffonsmallpage` on parts reprinting chords already shown, then
   `\smalleronsmallpage` (CLAUDE.md "Fitting the page").

Proposals are rated by the readability they leave (see the README), then
by a cheap estimate of the printed lines saved. `--measure`
asks the songbook's `scripts/checkpaper.py --measure a4|a5` for the real page
count, never with `--write`. The UI may use its own preview instead.
`checkpaper.py --measure` only takes songs under `songs/chords/`, so a draft
is measured in a scratch copy of the songbook (15 MB without `build/` and
`.git/`), never by writing into the real one. That works: a probe there
names the source lines that wrap (`--keep`, `paperprobe.wrap`).

## Chords inside a syllable (tier 2)

`hl\[E7]ubokou` becomes `\[E7]hlubokou`: the chord **moves to the start of
the syllable it is in** (decided with the user). Sites are often a letter off
(kytary's Samota: `D\[E]o tváře`). Syllables come from the **TeX
hyphenation patterns** for the song's `lang` (the `hyphenation` crate embeds
them), so the boundaries match what LaTeX itself uses. A song with no `lang`
is left alone. This changes where a chord prints, by design, so it is not
part of the identical-output check `\insertchorus` has.

## Milestones

1. [x] **CLI.** `convert` with `--format` and `-o FILE|-`, the legacy form
   unchanged, exit codes (1 failed, 2 bad usage), a saved bot check refused.
   `tidy`/`shrink`/`apply` come with their milestones.
2. [x] **Tier 1 in the printer.** Every chord-only part (not tablature) is an
   instrumental in bars: the source's `|` bars kept, otherwise one chord per
   bar, at least two slots, and `x2` → `\rep{2}`. Trailing chords one space
   apart, 4-space indent, `lang` from kytary's sheet (`cs`/`sk`/`en` only).
   Open: `lang` from the lyrics for the other sites.
3. [x] **Song scanner** (`src/tex/mod.rs`): parts with byte spans, numbers,
   switches, `\if…\fi` depth, `\insertchorus…`, `lang`. Gate (`cargo test --
   --ignored`): all 216 songbook songs scan, every part re-slices.
4. [x] **Tier 2 `tidy`** and `convert --tidy` (`src/tex/`):
   - [x] Exact repeated chorus → `\insertchorus`. Gate: tidying the
         songbook changed 43 songs, and all 43 typeset pixel-identical
         before and after on A4 and A5.
   - [x] Chord moved back across consonants to its syllable's start (TeX
         patterns, minima 1/1, never across a vowel, never onto another
         chord, not in instrumentals or vowel-less words). Precision: 147 moves
         on the finished songbook. ~60 sampled were correct syllables once
         the hum guard (`mmm\[Hm]m`) and the collision guard (`\[G]p\[C]í`)
         were in. They are import leftovers the hand edit missed. Applies only
         where `lang` is set, so on drafts only to kytary songs for now.
         Recall: Samota's draft gap 41 → 24 lines, 21 Guns 100 → 87, Jolene
         37 → 32.
   - [x] Hand-typed reminder chorus → `\insertchorus*` (runs first). Gate:
         13 songbook songs compared, 10 pixel-identical once the songbook's
         `refren.lua` stopped keeping a trailing chord's space before the dots
         (fixed there, uncommitted). The 3 others (no dots: Hallelujah,
         Yomara Nildar; `\iflargepaper` inside: Mississippi Blues) are now
         left alone by rule. A `\chordsoff` on a line of its own (Sea of
         Machines, Basket Case) was first read as a sung line; once it was
         not, 25 more songs gained reminders, all pixel-identical.
   - [x] A chord glued to the end of a word before a space and more words
         gets a space before it (`dál\[G] a` → `dál \[G] a`, the user: with
         `\chordsoff` the line read otherwise). The printer already places
         such a chord on the next word. 21 chords in 13 songbook songs.
   - [x] A chord on the consonants closing a word's last syllable moves to
         the syllable's start in Czech and Slovak (`schodec\[F]h` →
         `scho\[F]dech`, the user), and never stays inside `ch`. Not for a
         chord with a vowel after it: the patterns miss syllables in Czech
         too (`u-mět`), which first moved 84 chords wrongly. 4 moves on the
         songbook, all right.
   - [x] A chord inside an English word whose vowels stand together
         (`o\[G]n`, `gu\[D]n`, `hea\[F#]rt`) goes to the word's start: one
         vowel group is one syllable whatever the patterns say (the user:
         a chord cannot be sung on the "n" of "on"). Not for two vowel
         groups (`fire`), and not in Czech or Slovak, whose patterns know
         the syllabic r of `te-prv`, which a vowel count takes for one
         syllable. 20 moves in 11 songbook songs, checked one by one, all
         right. A final `e` after a consonant is silent in English (the
         user: `e\[G]dge`), not in `-ble`/`-tle`: 2 more moves
         (`na\[Bm]me`). Not a chord between two vowels standing together:
         `he\[E]art` would be right, but `be\[C]yond`, `cry\[D]ing` and
         `na\[Gm]ive` are two syllables, which counting vowels can't tell.
   - [x] Indentation (the user: editing breaks it): `tidy` sets each
         line's leading spaces as `latexindent -l latexindent.yaml` does.
         Compared with `latexindent` on all 218 songbook songs: the same
         but for one `latexindent` slip (Zlaté údolí's "(Harmonika)" inside
         `\iflargepaper`). It re-indents 14 songbook songs, hand-edited
         or never formatted.
   - [x] Blank lines in a row become one (the user's suggestion). A
         blank line ends a paragraph, and two end it once: four songbook
         songs typeset with and without their runs gave identical pages.
   - [x] No blank line inside a part, and one between two parts that
         touch (the user). Every songbook song with such a line, typeset
         with and without it on A4 and A5, gave identical pages. With the
         runs above it is one stage, run first, as the whitespace rule that
         takes lines out and puts them in; it gives the line each line came
         from, and every later change is reported on the song's own lines.
   - [x] The prelude's keys in one order (the user): what velkyzpevnik
         prints first, as it prints it (`by`, `ori`, `tun`, `tem`, `met`,
         `cap`), then the rest, `chr` last as the one over several lines.
         The printer writes it, `tidy` sorts a song's prelude into it.
         All 233 songbook songs move; eight typeset before and after gave
         identical pages, and `checksongs.py`/`checkkeys.py` find the same.
   - [x] Idempotent: moves first, then choruses on the moved text; a second
         pass over every tidied songbook song changes nothing.
5. [x] **Tier 3 `shrink` (until 0.6.0 `suggest`)/`apply`** (`src/tex/fit.rs`, `src/tex/measure.rs`):
   - [x] Proposals: `\chordsoff` / `\chordsoffonsmallpage` on a part repeating
         an earlier part's chords (the first keeps them, and chorded parts stay
         spread out, checked per paper and for proposals chosen together),
         `\insertchorus*` for a chorus with the same words (apostrophes
         ignored) and the same chords give or take one (not a chorus in
         another key or with its own ending: Eldorado, O blechách) or a full `\insertchorus`, and
         `\smalleronsmallpage` before the first part.
   - [x] `--measure`: the songbook's own `checkpaper.measure()` in a
         temporary root linking the songbook (no writes there), with the
         LilyPond cache in `~/.cache/chords_converter`. Fits = pages within
         the allowance (2 on A5 for `pap={…a5x2}`) and no line too wide.
   - [x] Precision: `shrink --fit a5 --measure` on all 198 songs marked for
         A5: 197 fit with nothing proposed. The one that doesn't
         (XindlX/VBlbymVeku, line 67 too wide) is confirmed by
         `checkpaper.py --measure a5`: its `a5` mark is stale.
   - [x] Spreading: a change may not add a break of the rule, neither for
         the part it touches nor for a neighbour it strands (counted before
         and after, per kind and paper). Every chord-hiding proposal on all
         216 songs (274), applied alone, checked by an independent script:
         no break added.
   - [x] A chorus is not shortened when a full `\insertchorus` after it
         reprints it (the reprint would go back to the chorus before).
   - [x] Too-wide lines: a verse's line number is right; a chorus's isn't
         known (the probe reports the chorus's first line), so only "a line
         of a chorus" is said.
   - [x] End to end on drafts: applying the first proposal and asking again
         stops. Forever And One gets the two `\insertchorus*` the hand edit
         chose. Africa runs out of proposals at 2 A4 pages: what the hand
         edit did there (joined lines, transposition) is not a lever here.
   - [x] `shrink --apply` (0.16.0, the user's idea): the first proposal
         taken, the song tidied and measured again, until it fits the
         `--fit` paper (A5 by default). Stops before a last resort unless
         `--last-resort`; a song it cannot fit is left as it was. Once it
         fits, a change a later one made unnecessary is left
         out, however readable (it was only when the later ones read as
         well, until a song came out with the second voice inline that
         the hidden chords after it had made unnecessary) (the song made again without it, the changes found by kind
         and part). Checked on eight songbook songs with their hand-placed
         `\chordsoffonsmallpage` taken out. It showed a corner: a part
         hiding its last lines inside could not be hidden whole any more,
         so only the smaller type was left; now it can, the
         switch inside going when the new one covers it.
   - [x] Rated for readability (0.3.0, decided with the user 2026-11-08):
         a score and a grade per proposal, listed by score within a stage.
         A chorus reminder (80) reads better than chords off (70), which
         reads better than a smaller type (20). Chords off loses 2 per
         printed line between a plain part and the nearest part before it
         showing the same chords (the user: "minimize the distance"); ties
         go to the later part. Layouts are weighed whole, and a better one
         reached only by showing chords again is offered as one move
         (1 2 R 3- 4 R 5 → hide 2 and 4, show 3). `sources` names the
         parts a proposal relies on (asked for by the UI session).
   - [x] Lines joined in pairs (0.4.0, asked for by the user 2026-11-08):
         every two lines of every part of a kind into one, offered only when
         every part of the kind can take it (even number of lines; no
         comment, switch, `\textnote`, `\if` or inner `\rep` in the way)
         the joined song typesets with no line too wide on A4 or A5 and no
         more pages. Rated 90: every word and chord stays. Its own command,
         `join` (0.5.0): the checks took Letter to Dana's `shrink` from
         0.8 s to 6.4 s on every click.
   - [x] Restructuring (0.5.0, suggested by the user 2026-11-08): parts
         with the latest chorus's words that aren't choruses may become a
         chorus, each its own proposal (the same words need not be the same
         melody), and nothing more; `tidy` and `shrink` do the rest
         (decided with the user: doing it all at once risks more).
         `category: "restructure"`. Letter to Dana: three "key change"
         unnumbered verses → three choruses → `tidy`: a chorus and two
         `\insertchorus` → `shrink`: `\insertchorus*` for each.
   - [x] Spreading is a preference, not a rule (0.9.0, the user): a change
         leaving a plain part with no chorded neighbour is offered as the
         last resort (30), down to chords on the first of a kind alone
         (later poor, 35, below the spread-out changes' 40: the user, on
         Space Oddity's third verse; only the smaller type is a last
         resort);
         `apply` no longer refuses it. `--fit a5` on a song that doesn't
         fit A4 lists the small-paper changes (smaller type too) after the
         every-paper ones instead of hiding them.
   - [x] Chords off for a part cut short or ending on `\nochord` (the
         user, Ženy mužů): it repeats an earlier part's chords when they
         are the same `\nochord` aside, or their start (two chords at
         least). 12 more proposals in 11 songbook songs, none lost.
   - [x] Instrumentals (0.8.0, the user): a row played again in a row is
         printed once with `\rep{n}` (`rep`, 85; 17 instrumentals in 15
         songbook songs; rows of `^` left alone), and `join` joins
         instrumental rows bar to bar, the meeting bar line once.
   - [x] Chorus reminders in a row (the user): the same `\insertchorus*`
         several times with only empty lines between is printed once with
         `\rep{n}`, a `shrink` proposal of kind `rep` (not `tidy`, the
         user). 9 songbook songs.
   - [x] Commands by purpose (0.6.0, decided with the user): `suggest`
         is `shrink` (the old name still works), and corrections moved to
         `check`, since fitting and correcting are different actions: an
         app that hides Make Smaller for a song that fits must still offer
         them. A chorus reminder needs the chorus's chords give or take one.
   - [x] `check`: typos (0.7.0, `src/tex/fit/typos.rs`). Copies of a line
         differing in one word by an apostrophe, diacritics or a letter (not
         when two parts differ in several lines: Hejno vran's chorus turns
         to "you" on purpose); mixed `'`/`’`; `~` in an English song. On the
         songbook: 5 songs with mixed apostrophes, 1 line to look at.
   - [ ] Later, maybe (the user): a chord standing in a pause at the start
         of a line, before the first word, moved onto the word, as one
         proposal for the whole song. Not for pauses between words: too
         much noise, and some are meant.
   - [x] Commas (0.10.0, the user): `join` puts a comma where the language
         wants one between the joined lines and names the lines no rule
         decides; `check` lists a Czech/Slovak clause word inside a line
         with no comma before it (50 on the songbook after leaving out
         prepositions, particles and "ale"). Two in one line were both
         `comma@<line>`, so `apply --id` reached only the first (found in
         the code review): the second is `comma@<line>.2` now, as a second
         typo on a line was already, and a test asserts every proposal of
         a song has an id of its own (the songbook too, `--ignored`).
   - [x] Marking a finding right (0.10.0, the user): `% nocheck` above a
         line, `% nocheck <kind>` for the song; `dismiss` in the JSON and
         `apply --dismiss`.
   - [x] Odd line counts and reasons (0.11.0, the user, Wind of Change):
         `join` pairs a part of an odd number of lines with the last line
         alone when every part of the kind has that number, and says for
         each kind it leaves why (`not_joined`).
   - [x] Chords split across lines unlike the other parts (0.11.0, the
         user): `check` kind `chordlines`, a chord after the last word in
         one part where the others have it before the next line's first
         (or the other way round). A finding, not a rule: none on the
         finished songbook songs, which were evened out by hand.
   - [x] Capitals mid-sentence (the user): `join` lowers the capital a
         joined second line starts with, unless a sentence ends before it
         or the song shows the word is a name; unsure words are named.
   - [x] The second voice inline on A4 (0.12.0, the user): `shrink`
         kind `multivoiceinline`, score 85, checked by typesetting A4
         with `--measure`.
   - [x] Chords hidden inside a part (0.13.0, the user): when a part's
         lines repeat the chords of its first lines, `shrink` kinds
         `chordsoffinside` and `chordsoffonsmallpageinside` (score 75) put
         the switch on a line of its own after them. Placed by hand in 40
         songbook parts, it finds the same line in all 40; 80 more parts
         could take it.
   - [x] Join lines in a part with a switch inside (the user): the lines
         pair as if the switch were not there, and it goes back; one that
         falls inside a joined line moves so the chords show over the whole
         line (a switch off after it, `\chordson` before it). Three more
         songbook songs get a join.
   - [ ] The second voice back on A5 (asked by the user, form: inline,
         `\multivoiceinlineonsmallpage`). Not decided where: it adds to
         A5, so it needs typesetting, which `tidy` never does.
   - [ ] English line starts in lowercase, as a `check` finding (asked by
         the user). Not for `tidy`: of 62 lowercase English line starts in
         the songbook, many are a word split across lines (`ful\[Em]fils`)
         or a song's own style (Hey Jude), so it is a person's call.
   - [x] A missing `~` after a Czech one-letter word (the user, "to make
         it clean", though lines rarely wrap): `tidy` ties it, in Czech
         and Slovak songs; 1031 songbook lines. A tie before a chord
         (`a~\[C]zem`) prints pixel-identical.
   - [x] Any chord ending a word gets a space before it (`vzít\[D]` →
         `vzít \[D]`, the user: "always, no exceptions"); punctuation after
         it goes before it (`šel\[D],` → `šel, \[D]`). 135 in the
         songbook.
   - [ ] Spelling against the Hunspell dictionary of the song's `lang`
         (installed: `/usr/share/hunspell`), listed, never fixed.
   - [ ] Re-breaking lines at other points stays a human judgement;
         `shrink` names the too-wide lines.
6. **Corpus checks (`printer-gap`).** Drafts move closer to the finished
   songs. `shrink` on *finished* songs proposes almost nothing, and every
   proposal there is a false positive to examine. (`tidy` on finished songs
   does find real work: import leftovers nobody fixed by hand.) The gates
   that read the songbook are `#[ignore]` tests (`cargo test --
   --ignored`, under two seconds): every song scans, every proposal has an
   id of its own, every proposal applies and leaves a song that can be
   asked again, and `tidy` settles in one pass. The `--json` shape is
   pinned by a test of its own (`the_json_listing_keeps_its_shape`), and
   CLAUDE.md lists the stderr phrases the UI reads (from the code review).

## Done once ZubuvZpevnik had it

- **A full chorus reprint with chords off.** The songbook spelled it
  `\insertchorus[n][setup]` (`[]` for the latest chorus). Tidy rule: a copy
  identical in words and chords to the latest chorus, turning only more
  chords off, becomes `\insertchorus[][\chordsoff]`. Gate: 21 songbook
  copies, pixel-identical on A4 and A5. With it, setup on lines of its own
  joins the opening line (140 lines, pixel-identical), so every rule finds
  the switches in one place. Still open: `shrink` could offer
  `\insertchorus` → `\insertchorus[][\chordsoffonsmallpage]` as a chords-off
  lever.

## Notes for the UI session
- Exit codes changed: 1 when the song could not be read or written (it used to
  exit 0 even then), 2 for a wrong command line. The UI's CLAUDE.md says the
  converter "exits 0 even when writing failed". That is no longer true.
- `convert <source> -o -` prints the song to stdout, and `-o FILE` writes it
  where the UI wants it. Either can replace the temp directory and parsing
  the `Saving output to:` line, which still works as before.
- A saved bot-check page is refused (exit 1) instead of turning into
  `UnknownArtist/UnknownTitle.tex`. An unsupported URL no longer dumps the
  page's HTML to stdout.
- Drafts changed: indented part content, chord-only parts as instrumentals in
  bars, `lang` on kytary songs, and Czech chord names made English on
  English kytary songs. The captured outputs in `tests/data/converter/` are
  older than this.
- Output uses only macros in the UI's `knownSongCommands`, except
  `\textquotedbl` (from the stray-quote fix, commit 2cac66e). Add it there.
- Rebuild the converter (`cargo build --release`) after changes.
- Fetching gives up after 50 s in all (`FETCH_BUDGET` in `main.rs`, from the
  code review): a request may take 30 s, a retry only what is left of the
  50, so the app's 60 s watchdog always hears the converter's message
  rather than killing it mid-retry.
- The text printer is the inverse of the text parser, and a test says so
  (`a_song_written_out_and_read_back_is_the_same`, from the code review).

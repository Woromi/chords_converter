# Chords converter

## Usage
The first argument is the input source, the second (optional) is the output
format (`text`, `latex`, `debug`; defaults to `latex`). Output is written to
`out/<format>/<artist>/<title>.<ext>`, and the path is printed as
`Saving output to: <path>`.

```
# From a supported website
cargo run -- <url> <output_format>

# From a local text file (chords over lyrics)
cargo run -- song.txt latex

# From a page saved in a browser
cargo run -- kometa.html latex

# Pasted directly into the console (finish with Ctrl-D)
cargo run -- - latex
```

`convert` does the same with options: `--format` names the output format,
and `-o FILE` writes the song to a file of your choosing, or `-o -` to
standard output, for a program that keeps the song itself:

```
cargo run -- convert <url> -o Song.tex
cargo run -- convert kometa.html --format text -o -
```

`--tidy` also makes the improvements below to the draft, and `tidy` makes
them to a song that is already in the songbook:

```
cargo run -- convert <url> --tidy
cargo run -- tidy ../ZubuvZpevnik/songs/chords/Hoboes/Samota.tex        # rewrites the file
cargo run -- tidy Song.tex -o -                                          # prints it instead
```

`tidy` changes only the bytes it means to and lists each change on stderr.
The file is rewritten only when something changed, and through a file beside
it, so it is never left half written.

- **Runs of spaces become one, and spaces ending a line go.** TeX reads
  them that way already. Indentation, comments (which may hold text lined
  up by hand) and the space of a control space `\ ` are kept. On the
  songbook: 152 lines in 49 songs, all typeset pixel for pixel the same.
- **Blank lines as the songbook sets them: one between parts, none inside
  a part.** Blank lines in a row become one, a blank line inside a part
  (right after `\beginverse` too) goes, and two parts on touching lines,
  `\insertchorus` counted as a part, get one between them. A blank line
  only ends a paragraph, and there it has ended already, so the song prints
  the same. A line holding a comment is not blank and stays, and parts
  with `\fi` or a comment between them are left as they are. On the
  songbook: 33 runs in 26 songs, 7 blank lines inside parts (in verses,
  instrumentals, after `\beginverse*`) and 2 places where parts touched;
  typeset before and after, on A4 and A5, the pages are identical.
- **The prelude's keys in the songbook's order**: what the large book
  prints first, in the order it prints it (`by`; `ori`, `tun`, `tem` from
  the box at the top right; `met`, `cap`), then `lang`, `key`, `tags`,
  `src`, any other key, `pap`, then `chr` and `str` (chord diagrams and
  strumming patterns, over several lines) last. A key commented out
  (`% cap={},`) and a value over several lines move whole; a key that
  lost its place at the end gets its comma. A prelude with a line that is
  no one key (a remark, a blank line, two keys on a line) is left alone.
  The drafts come in this order already. Keys are read by name, so the
  song prints the same: songs typeset before and after gave identical
  pages, and the songbook's checks find the same.
- **Indentation as the songbook's `latexindent` sets it**, which an editor
  easily breaks: four spaces a level, the prelude's keys one level in, a
  part's lines one level inside `\begin…`/`\end…`, the lines inside
  `\if… \else \fi` one level in, and a value or argument spread over
  lines (`chr={…}`, a long `\enquote{…}`) further in. Only the spaces
  before a line's first character change, which TeX skips. On all 218
  songbook songs it sets what `latexindent -l latexindent.yaml` sets (one
  `latexindent` slip aside), without needing it installed.
- **A chord ending a word gets a space before it**, always: `dál\[G] a
  les` → `dál \[G] a les`, `vzít\[D]` → `vzít \[D]`. Glued to the word,
  the chord belongs to no syllable, and with `\chordsoff` the line reads
  otherwise. The word's punctuation goes before the chord (`šel\[D],` →
  `šel, \[D]`), or the lyrics would print `šel ,`. Chords inside a word
  or inside a `{…}` group, and instrumentals, stay as they are. On the
  songbook: 135 chords. The printer never writes it this way in the first
  place.
- **A one-letter word is tied to the next in Czech and Slovak** (`lang`
  `czech` or `slovak`): `v lese` → `v~lese`, `a když` → `a~když`, for
  `a i k o s u v z` in either case, as Czech typography keeps them off
  the end of a line. Before a chord the tie goes before it, `v~\[G]lese`
  (it prints the same). Only a word on the same line is tied to; a letter
  inside a word with a chord in it (`D\[E]o hory`), instrumentals and
  control words stay. On the songbook: 1031 lines; songs that fit print
  the same, since their lines do not wrap.
- **Setup on lines of its own moves onto the opening line**:
  `\beginverse` followed by a line `\chordsoff` becomes
  `\beginverse\chordsoff`. Only the lines before the first sung one move,
  and only part setup (`\chordsoff`, `\chordsoffonsmallpage`, `\memorize`,
  `\replay`, `\usechords`, `\copychords`, `\transpose`,
  `\smalleronsmallpage`, `\multivoiceoff`), never a line with a comment. TeX
  reads both the same; on the songbook 140 lines moved, all typeset pixel
  for pixel the same.
- **A chorus typed out again becomes `\insertchorus`**, when it is the same
  as the latest chorus, word for word and chord for chord, with the same
  number and the same switches after `\beginchorus`. `\insertchorus`
  reprints that chorus exactly: 43 songbook songs tidied this way typeset
  pixel for pixel the same, on A4 and A5. A song whose choruses sit inside
  `\iflargepaper … \fi`, or replay chords (`^`, `\memorize`), is left alone.
- **A copy that only turns the chords off becomes
  `\insertchorus[][\chordsoff]`** (or `[][\chordsoffonsmallpage]`, `[2][…]`
  for chorus 2): the second bracket runs inside the reprint. A copy showing
  chords the latest chorus hides stays typed out. On the songbook: 21
  copies (Hallelujah, Yomara Nildar, …), all typeset the same. It needs a
  songbook whose `\insertchorus` takes the second bracket.
- **A copy that sings the chorus and then more becomes `\insertchorus` and
  a `\plus{…}` line for each line more** (the last line again, a tag),
  chords and all; the package prints them under the reprint, marked **+**.
  It is the one rule here that changes the page, by that mark, as the song
  spec asks: a chorus that comes back is never retyped. Only a copy with
  the chorus's own switches, and only plain lines (no comment, no switch)
  go into a `\plus`. It needs a package with `\plus` (`b592e71`).
- **The other way round: a line only the first chorus sings becomes its own
  `\plus{…}`** line, and its copies `\insertchorus`. The package prints a
  part's own `\plus` lines with it, marked **+**, and leaves them out of
  every repeat, so a copy is compared with the chorus up to them. Not when
  a full `\insertchorus` reprints the chorus whole before the copy (it
  would lose the line), nor when the chorus switches chords inside. It
  needs a package that leaves a part's own `\plus` lines out of repeats
  (`9ac1216`).
- **A reminder typed out by hand becomes `\insertchorus*`**: a chorus of one
  sung line, chords off (`\chordsoff` on the opening line or on a line of
  its own before the words), ending in `...`, the rest commented out, with the
  words of the latest chorus's first line. That is what `\insertchorus*`
  prints. A reminder in words of its own, without the dots, depending on
  the paper (`\iflargepaper`), or showing chords stays as written. So does
  one that a full `\insertchorus` after it reprints. Words count as the
  reminder prints them, the main voice of a `\multivoice`. One typed without
  a two-voice label ending the first line (`\role{Ty}{Arjen}`, which the
  one-voice reminder would cut to `Ty`) becomes
  `\insertchorus*[][\rolesoff]` (Connect the Dots). One typed without a
  one-voice label stays: the label may have been forgotten, and putting it
  back shows on the page. On the songbook this
  replaced 57 reminders in 34 songs, all typeset pixel for pixel the same
  (with the songbook's `\insertchorus*` dropping a trailing chord before its
  dots, as it now does).
- **A chord drawn inside its syllable moves to the syllable's start**:
  `hl\[E7]ubokou` becomes `\[E7]hlubokou`, `D\[E]o` becomes `\[E]Do`.
  Sites draw a chord over the vowel and leave the consonants that open the
  syllable in front of it. Syllables come from the TeX hyphenation patterns
  for the song's `lang`. Those patterns don't know every syllable (English
  ones find none in "melodies"), so a chord only moves back across
  consonants, never across a vowel. Two exceptions. In English, a word
  whose vowels stand together (`on`, `world`, `strength`) is one syllable
  whatever the patterns say, so a chord inside it goes to its start
  (`o\[G]n` becomes `\[G]on`), and so is one ending in a silent `e`
  (`e\[G]dge`, `na\[Bm]me`, but not `ta-ble`). A chord between two vowels
  standing together stays (`be\[C]yond`, `cry\[D]ing`): they may be two
  syllables. In Czech and Slovak the
  patterns are trusted (they know the syllabic r of `te-prv`), and a
  chord on the consonants closing a word's last syllable moves to the
  syllable's start: `schodec\[F]h` becomes `scho\[F]dech`. And a chord
  never stays between the two letters of `ch`. This one does change where
  a chord prints, which is the point.

### Fitting a page: `shrink`, `join` and `apply`

Some changes alter what a song prints, so a person decides on them.
`shrink` lists them, rated and most readable first, and `apply` makes the
ones chosen:

```
cargo run -- shrink Song.tex --fit a5 --measure
cargo run -- apply Song.tex --id chordsoff@31          # then shrink again
cargo run -- join Song.tex                             # lines joined in pairs, checked
cargo run -- shrink Song.tex --apply --fit a5          # all of it, until it fits
```

```
Song.tex
  A4: 1 page, fits
  A5: 2 pages, does not fit
  It fits A4: the changes for small paper only.
  Proposals by paper, the most readable first (score 0-100):
   for small paper only:
     60 fair        chordsoffonsmallpage@35      verse 3 repeats the chords of verse 1: \chordsoffonsmallpage (~6 lines)
     20 last resort smalleronsmallpage@13        set the song a size smaller on small paper (8 pt): \smalleronsmallpage (~7 lines)
```

- **Two stages.** A song that overflows A4 overflows A5 too, so it is first
  fitted to A4 with changes that act on every paper: `\insertchorus*` for a
  chorus sung again with the same words and chords, give or take one chord
  (or reprinted with `\insertchorus`; a chorus in another key keeps its
  chords, since the reminder prints none), `\chordsoff` on a part that
  repeats the chords of an earlier one: the same chords, `\nochord` aside,
  or the start of them for a part cut short (a last chorus of three
  lines). A part replaying its chords with `^` plays the ones its type
  memorised (the first part of the type with chords, or a later one
  saying `\memorize`), and plays them all when it has as many `^` as they
  are chords, so its chords can be hidden too. Once A4 fits, the changes act on small paper only:
  a chorus reprinted in full (`\insertchorus`) shortened to its reminder
  there alone, `\iflargepaper\insertchorus\else\insertchorus*\fi` (its
  `\plus` lines, if any, in both branches, the whole over several lines), as
  readable as the reminder on every paper and so before any chords hidden;
  `\strummingoffonsmallpage` for a song with strumming patterns (A5 prints
  them a row each under the capo note), `\chordsoffonsmallpage`, then
  `\smalleronsmallpage` as the last resort.
- **Rating.** Each proposal has a score from 0 to 100 for how readable it
  leaves the song, and a grade: good (75 and up), fair (55), poor (35), last
  resort. Within a stage they are listed by score, then by the lines they
  save. Best is a song with all its words and all its chords, so every
  change costs something:

  | Change | Score | Why |
  |---|---|---|
  | join lines in pairs | 90 | every word and chord stays where it is sung |
  | an instrumental's row or a chorus reminder again, once with `\rep{n}` | 85 | nothing looked up elsewhere, only counted |
  | the second voice inline on A4 | 85 | every word and chord kept; which words go together read from the brackets |
  | `\insertchorus*`, on every paper or on small paper alone | 80 | one glance back to the chorus, and back |
  | `\chordsoff`, `\chordsoffonsmallpage` inside a part | 75 | the chords a line or two back, in the same part |
  | `\chordsoff`, `\chordsoffonsmallpage` in the last `\plus` line of a full `\insertchorus`, playing a line of the chorus again | 75 | the chords a line or two back, in the chorus just reprinted |
  | `\strummingoffonsmallpage` | 72 | every word and chord kept; the pattern, read once at the top, is not on A5 |
  | `\chordsoff`, `\chordsoffonsmallpage` | 70 | words read here, chords somewhere else, line after line |
  | `\smalleronsmallpage` | 20 | the whole song harder to read |

  Chords inside a part: when the lines of a part play the chords of its
  first lines again (a verse going D A Hm G two lines at a time), the
  switch goes on a line of its own after those first lines, as the
  songbook already does by hand. Line is compared with line, the reader's
  way, and a line may leave out a first chord still sounding from the
  line before. The fewest first lines that repeat to the end of the part
  keep their chords. A part hiding chords so still lends them to a later
  part without any, since every chord is shown in it once.

  The second voice inline: A4 stacks `\multivoice{main}{second}` in a
  row of its own under the line, and `\multivoiceinline` prints it
  `main (second)` on the line instead. A5 drops the second voice by
  default (`a5layout.cfg`), so the proposal leaves A5 as it is:
  `\iflargepaper\multivoiceinline\fi` after the prelude, or, in a song
  that brings the voice back on A5 with `\multivoiceinlineonsmallpage`,
  that switch made `\multivoiceinline`. The lines get longer, so it is
  offered only with `--measure`, once A4 is typeset with it and no line
  came out too wide and no page was added (California Dreamin' is
  refused: two lines would wrap). Nor is it offered when a second voice
  sits inside a word, a letter right after the group
  (`{\multivoice{count}{five}}down`): stacked it reads as one word,
  inline it would be `count (five)down`.

  Where chords go off counts too. A part without chords is read with the
  chords of the nearest part before it that shows the same ones, so it
  loses 2 for each printed line between them (a full `\insertchorus`
  counting the whole chorus), on the paper where that is further, and for
  any other part it sends further back. A verse right below the one it
  repeats loses nothing. Of two as near, the later goes first, so chords
  stay towards the beginning: `V R V R V R` loses the last verse's chords,
  `V V R V V R V V R` the second verse of the last pair. Every layout with
  one more part without chords is weighed as a whole, and when the best
  one needs chords shown again somewhere, that is one proposal ("hide the
  chords of verse 2 and verse 4 and show them again in verse 3"), so taking
  the first proposal each time never leads into a corner. Small paper never
  gets more chords back than it loses. The saving is an estimate in printed
  lines, a chord row counting as one; a change that saves none is not
  offered.
- **Joining lines: `join`, a command of its own.** Every two lines of every
  part of a kind (all verses, say) become one: fewer, longer lines, all of
  one musical length again. It is offered only if every part of the kind
  can be joined alike (no comment, chord switch inside a line, `\textnote`,
  `\if…` or `\rep` before a part's last line in the way), and only once
  the joined song is typeset with no line too wide on A4 or A5 (nor one
  already). A chord switch on a line of its own (`\chordsoff`,
  `\chordsoffonsmallpage`, `\chordson`) is not in the way: the lines are
  paired as if it were not there, and it goes back where it was. One that
  would fall inside a joined line goes to the side that keeps the chords
  over the whole line, a switch off after it and `\chordson` before it;
  a switch off after the last pair has nothing left to hide and goes.
  Parts of an odd number of lines keep the last line alone, when every
  part of the kind has that number and the last line is about as long as
  two joined (at least 60% of their letters, on average): a verse of two
  half phrases and a whole one ("I walk along the river / Down to the old mill /
  Waiting for the morning train to come") comes out as two whole ones, while a
  chorus ending in a short hook stays as it is. For each kind it leaves as
  it is, `join` says why (`Not joined:`, and `not_joined` in the JSON):
  the line counts, the line in the way, or the paper a joined line is too
  wide for. That is a typesetting run per kind of part,
  seconds on a long song, so `shrink` leaves it out and `join` does it on
  request. Its output is `shrink`'s, and its ids work with `apply`.
  Where two lines meet and the first ends without punctuation, the
  language's rule decides on a comma: one before a word opening a clause
  (Czech `že`, `když`, `aby`, `který`, `ale`…; English "but"), none before
  `a`, `i`, `nebo` / "and", "or". Where no rule tells, there is none, and
  the description names the lines that may want one.
  A capital the second line starts with goes lowercase when the first
  line does not end a sentence (`.`, `!`, `?`, `…`): English sites capitalise
  every line. It stays for "I", a word in capitals, a quotation, a word the
  song writes with a capital mid-sentence elsewhere (a name), and in German.
  A word the song writes lowercase nowhere else (and, in English, that is
  not a common word like "it's" or "from") is made lowercase too, but named
  in the description, for a person to check it is not a name.
  Instrumentals join too, bar to bar: `| a | b |` and `| c | d |` become
  `| a | b | c | d |`, the bar line where they meet written once; one
  with a `\rep` row is left alone.
- **Rows played again.** An instrumental's row written several times in a
  row is printed once with `\rep{n}` (kind `rep`); a row that already ends
  with `\rep{k}` counts k times. Rows of `^` are left alone: each `^`
  replays the next chord remembered, so rows written alike play different
  chords. On the songbook: 17 instrumentals in 15 songs. The same goes
  for a chorus reminder several times in a row, with only empty lines
  between (the same `\insertchorus*`, number and setup alike):
  `\insertchorus* \rep{2}`, also kind `rep`. 9 songbook songs.
- **Chords stay spread out where they can.** The first part of a
  kind always keeps its chords, and a part that loses them should still
  have a chorded neighbour of its kind, on each paper. A change that leaves
  one without is still offered, since a song that fits no other way may
  keep chords on the first part alone. It is graded poor (35), below
  every change that keeps chords spread out (40 at the least) and above
  a smaller type, but not a last resort: `shrink --apply` takes it
  without `--last-resort`.
- **`--measure`** typesets the song with the songbook's own
  `checkpaper.py` (the reference measurement, not imitated) and says
  how many pages it takes and which lines are too wide. A song fits when it
  takes one page (two for `pap={…a5x2}`) and no line is too wide; a too-wide
  line is re-broken by hand. The song is measured in a temporary copy of the
  songbook's layout, so a draft that isn't in the songbook yet can be
  measured too, and nothing is written into the songbook. The songbook is
  `../ZubuvZpevnik` unless `--songbook DIR` says otherwise. The package and
  its scripts are the songbook's submodule `zubuvzpevnik/` (a songbook from
  before the package became a repository of its own has `scripts/` at its
  root, which still works), or the package `--package DIR` names (since
  0.14.0). Once a song fits, record it with
  `zubuvzpevnik/scripts/checkpaper.py --measure a5 --write <song>` there.
- **`--apply`: until it fits.** `shrink --apply` does what a person
  following the listing does: it takes the first proposal, tidies the
  song, measures it again with `checkpaper.py`, and goes on until the song
  fits the paper `--fit` names (A5 unless given). Fitting A5 means fitting
  A4 too, so while A4 overflows the changes for every paper come first, as
  the listing has them. A change that lengthens lines (joined lines, the
  second voice inline) is taken only once typesetting shows no line too
  wide, which `shrink` alone leaves to `join`. Every step is measured,
  since a measurement tells the pages, not by how much a song overflows:
  a few seconds a step.
  - It stops before a **last resort**, the smaller type (20), and names
    it; `--last-resort` lets it go on. Chords hidden down to the first
    part of a kind alone (35) come before it, as the song spec orders the
    levers.
  - Once the song fits, each change but the last is tried **left out**,
    the song made again without it: one a later change made unnecessary
    goes, however readable, so only the changes the paper needs stay
    (the second voice inline taken first goes again when the chords
    hidden after it fit alone).
  - **All or nothing**: a song it cannot fit is left as it was, and the
    changes it tried are listed as `tried, not made:`. Chords hidden
    without the song fitting cost the reader and buy nothing.
  - Each change is listed on stderr as `<file>:<line>: <description>`,
    the line where it was made. The song is rewritten in place unless
    `-o FILE` or `-o -` says otherwise. `--json` prints `fits`, `stopped`
    (`fits`, `nothing_left`, `last_resort`), the `last_resort` held back,
    the `steps` and the pages `measured` last.
  - A part that hides its last lines with a switch inside can still be
    hidden whole later, the switch inside going. Without that, following
    the ranking step by step could lead into a corner where only the
    smaller type was left.
- **Descriptions name the parts** as a person counts them: "verse 3" as the
  page numbers it, "the 2nd chorus" (a reprint with `\insertchorus` counts
  as sung again), "the 1st chorus R2" for a numbered one, and a part type a
  song defines for itself by its macro ("the 2nd `\beginbridgeb` part").
  The `line` field still gives the line in the file.
- **`--json`** gives the same for a program, each proposal with its `score`,
  its `grade`, its edits as UTF-8 byte offsets into the file, and `sources`:
  the parts it relies on (where hidden chords are still shown, the chorus a
  reminder stands for), each as its first line and its bytes from `\begin…`
  to the end of `\end…`.
- **`apply`** finds the proposals afresh in the file as it is, so an id from
  an older `shrink` that no longer applies is refused. Proposals that change
  the same text are refused together; apply one, then shrink again. An id
  is `<kind>@<line>`; a second finding of a kind on the same line (two
  commas wanted in one line) is `<kind>@<line>.2`, and so on, so that each
  can be applied on its own.
- **`--fit a5` on a song that doesn't fit A4** lists the changes for every
  paper first and the ones for small paper only after them (a smaller type
  among them: the songbook has none for A4); once A4 fits, only the latter.

### Corrections: `check`

`check` lists what may be wrong in a song, whether it fits a page or not,
in the same format as `shrink` (`--json` too), and `apply` makes the ones
chosen. Fitting and correcting are different actions, so neither lists the
other's proposals (`shrink` was called `suggest` until 0.6.0; that name
still works).

```
cargo run -- check Song.tex
```

- **A chorus typed as something else.** A part with the words of the
  latest chorus that isn't a chorus (a modulated chorus a site marked "key change" comes in as
  unnumbered verses) may be the chorus sung again. Only a person can tell
  (the same words need not be the same melody), so each such part is a
  proposal of its own, and it only makes the part a chorus, its chords
  kept. The rest is the other rules, a step at a time: `tidy` makes a
  chorus typed out again `\insertchorus`, and `shrink` then offers
  `\insertchorus*`. Its `category` in the JSON is `"restructure"`.
- **Typos, the song checked against itself** (no dictionary): a line sung
  more than once whose copies differ in one word, by an apostrophe,
  diacritics or one letter in a word of four or more (`Ill` beside `I'll`).
  The rarer form is offered the commoner one, and with as many of each, the
  fuller: with the apostrophe, the diacritics, or the longer word. Two
  parts that differ in more than one line differ on purpose (a chorus sung
  to "you" the second time) and are left alone. A word with a chord inside
  is named, but fixed by hand.
- **Apostrophes typed both `'` and `’`**: all made the commoner kind (TeX
  prints them alike; this keeps the source consistent).
- **`~` after a word in an English song**: a space. Ties are for Czech and
  Slovak; `\lrep~` and `~~~` for spacing stay.
- **Sharps and flats typed as signs in chords** (kind `chordsigns`):
  `\[C♯m]`, `\[B♭]` become `\[C#m]`, `\[B&]`, all in one finding. They
  print, but `\transpose` moves the letter and keeps the sign as text
  (`\[B♭]` up two is C#♭), and `checkkeys.py` cannot read them.
- **Quotation marks typed by hand** (kind `quotes`): `„…“`, `“…”` or
  `"…"` in a part become `\enquote{…}`, which sets the marks of the song's
  language. Marks pair in order, a quote may run over lines; a pair whose
  braces don't balance in between is left alone, and an opening `„` the
  part never closes is named for a person to close. Single quotes are not
  looked at, `’` being an apostrophe too.

- **Chords split across the lines unlike the other parts** (kind
  `chordlines`): parts of a kind with the same chords in the same order
  and as many lines, where one has a chord sung between two lines at the
  end of the first and the others at the start of the second (or the
  other way round). The split most parts share is offered to the rest
  (the first part's on a tie). Only a chord after the last word or before
  the first moves, and only where the others have it so; a verse may
  really be sung differently, so it is a finding, not a rule.
- **A missing comma, in Czech and Slovak**: a word opening a clause inside
  a line with no comma before it (`vím že` for `vím, že`). Not after a
  preposition (`na kterém`), nor after a particle leading into the clause
  (`tak ať`, `jen aby`, `i když`), and not for `ale`, which inside a
  clause is a particle.

Corrections have no readability score: their `score` is 0 and their
`grade` is `correction`, and their `category` is `restructure` or `typo`.

**Marking a finding right.** Some findings are right as they are. A line
`% nocheck <kind> …` of its own above a line confirms the findings of those
kinds on it (`% nocheck comma`, `% nocheck typo comma`), and leaves the other
checks of that line on; a bare `% nocheck` (songs marked before 0.15.0)
confirms all of them. Apostrophes and ties are about the whole song: their
`% nocheck apostrophes` / `% nocheck tie` may stand anywhere. The same marks
are read by the songbook's `checkkeys.py` and `checksongs.py`. `check --json` gives each finding the edit that adds the
mark (`dismiss`), and `apply --dismiss ID` adds it from the command line.
A mark inside a part goes along above the line when lines are joined.

The tool exits with 1 when the song could not be read or written and with 2
when the command line is wrong, so a caller need not read the messages to
know it failed.

### Supported websites
| Site | Metadata read besides the song |
| --- | --- |
| `akordy.kytary.cz` | capo, language |
| `pisnicky-akordy.cz` | key |
| `blivnik.cz` | capo, chord diagrams, the date the sheet was added, the writer's remark |
| `ultimate-guitar.com` | key, capo, tuning, strumming patterns, a tempo or time signature the tabber's remark names, the remark itself |
| `guitartuna.com` | key, tempo, time signature, tuning, capo |

A site that says the song needs no capo (kytary's "pražec 0", blivnik's
`[CAPO:0]`, Ultimate Guitar's "Capo: no capo") leaves the draft without a
`cap` key; one that says nothing leaves `% cap={},` for a person to fill in.

However differently the five sites store a song, underneath it is the same
"chords over lyrics" layout — so each parser only undoes what its site did to
it (its markup, its brackets, its JSON) and hands the sheet to the text parser,
which is where the chords, the sections and the tablature are read. What one
parser learns to read, all five can.

GuitarTuna lays a song out by the beat rather than by the column, so there is
no sheet to read off the page as it stands. It does, however, write every chord
into the lyrics for screen readers, right where the chord is played — and that
is the column the parser writes it back out in.

Ultimate Guitar keeps the sheet in a JSON blob the page ships for its own
scripts, not in the HTML, so the parser reads it from there. The capo, the
tuning and the key are kept beside the sheet rather than in it — the site
prints them in the header above it, and a tab whose remark never mentions a
capo is played with one all the same — so the header is read first and the
tabber's remark only fills in what it left out. A song credited to several
artists gets them all, listed with commas whatever the site writes between
them (`by={Jan Novák, Petr Svoboda}`), as the songbook lists them.

The strumming patterns the site draws above the sheet are in the same blob,
a number a stroke, and become the song's `str` key, one
`\strum{label}{pattern}` each. The site has more strokes than `\strum`
draws (`D`, `U`, `x`, `-`): an accented stroke is written plain, a muted
stroke and a palm-muted strum as `x`, a pause and a rest as `-`. The main
pattern (the only one, or the one the site calls "Whole Song") goes first
and without a label, the way the book prints it. A pattern in triplets has
no `\strum`, so the draft only mentions it, `% strumming={Chorus in
triplets},`.

Ultimate Guitar also turns away
anything that does not look like a browser, which is why pages are fetched with
the headers one sends, a cookie jar and a couple of retries (50 seconds in
all, so that a program running the tool hears why before it gives up on
it). Should a page still
come back as a bot check, open it in a browser, save it and pass the saved file:
a saved page is recognised by the markup its site is built on, so it needs no
address, and the one the page records is what the song names as its source.

### When a site answers with a bot check
pisnicky-akordy.cz stands its whole site behind a Cloudflare challenge, which it
serves with a 403 where Ultimate Guitar serves its own with a 200 — so it is the
body, not the status, that says a challenge came back instead of the song.

That challenge is answered by running its JavaScript, and no plain HTTP client
runs any: looking more like a browser does not help, and neither does looking
like one down to the TLS fingerprint — Chrome, Firefox and Safari fingerprints
are all turned away just the same. Retrying is therefore pointless too, so a
recognised challenge is reported at once rather than asked for three times over.

Two things do get past it, both by way of a browser that has already been let
in:

```
# 1. Save the page from the browser (Ctrl-S) and pass the file
cargo run -- page.html latex

# 2. Lend the tool the clearance the browser holds
export CHORDS_COOKIE='cf_clearance=<value>'
export CHORDS_USER_AGENT='<what navigator.userAgent prints>'
cargo run -- <url> latex
```

The cookie is in DevTools → Application (Storage) → Cookies, on that site.
Cloudflare ties it to the browser that earned it and to the address it was
earned from, so `CHORDS_USER_AGENT` has to be that same browser's, which
`navigator.userAgent` in the console prints. It lasts a while rather than
forever; when it lapses, copy it again or fall back on the saved page. Both
variables apply to every site, so a `cf_clearance` for one is best exported only
for the run that needs it.

### Text input format
Plain-text songs use the common "chords over lyrics" layout — a line of chords
positioned above the lyric line it belongs to. The header, `Label: value`
metadata block and section markers are all optional:

```
Example Band - Morning Train
============================
Key:   C
Capo:  0

[Verse]
C                     G
When we all go to the river and back

R:
Am            G/B
Row the boat, row away
```

Sections can be marked with `[Brackets]`, with inline markers such as `R:`,
`Ref:`, `1.`, `Intro`, `Bridge`, `Outro` (Czech and English), or with the same
markers written in brackets of their own — `(1)`, `(R)`, `(I)`. A marker may
share its line with what follows it — both `1. When we all go` and
`Intro: | C  G | Am  F |` are understood. A blank line ends the current block.
A block no marker named and with nothing to sing in it — a line of chords on
its own — is read as the intro when it opens the song and as an instrumental
part anywhere else.

The marker gives its columns up rather than its place: it is blanked out, so
the chords above it keep standing over the syllables they were written over.
The margin a whole block shares — the one a "1." only its first line carries
leaves behind — is then dropped from the block as a whole, chords and lyrics
together.

Both standard (`C#m7`) and Czech (`Cis`, `Dmi`, `As`) chord names are
recognised, sharps and flats typed as signs too (`C♯m`, `B♭` are read as
`C#m`, `Bb`, which the songs package can transpose), with the bass note
written either `C/E` or `C\E`. Bar lines and
repeat marks (`|`, `:||`, `x2`) may share a line with chords. `N.C.` — *no
chord*, the mark for a passage that goes on with none under it — is read as a
chord of its own, so the line it stands on still reads as a line of chords and
it keeps the column it was written in; however it is spelled (`N.C`, `NC`,
`N/C`), LaTeX gets it as `\[\nochord]`.

A minor chord is written out the short way whatever the source called it:
`Emi`, `Dmin` and `Em` all come out as `Em`, `Hmi7/Fis` as `Hm7/Fis`, and the
key the page names the song's is shortened with them. Only the "mi" goes — the
root is left as the source spelled it, so `Cis` stays `Cis` and `H` stays `H` —
and it only goes where it stands directly behind a root, which leaves the `mi`
of the lyrics alone. A chord keeps the column it was written in, so shortening
its name does not move it off the syllable it is sung on. Tabs are expanded
to 8-column tab stops, so a chord line indented with tabs still lines up with
the lyrics below it.

The header is only read when the first line is underlined with `===` or
followed by metadata. Every `Label: value` line in that block is kept: the
labels the song model knows (`title`, `artist`, `key`, `tempo`, `meter` or
`time signature`, `tuning`, `capo`, `language`, `source`, plus Czech
equivalents) fill in its fields; a `Strumming:` line is a pattern of
`D U x -` (`Strumming: D-DU-UDU`), a part's with its name before an `=`
and sixteenths marked `[16]` (`Strumming: Chorus = [16] D-DUD-DU-UD--UDU`),
and becomes `\strum` in LaTeX; the
rest (`Year`, `Album`, `Writers`, ...) are carried through to the output — as
commented-out keys in LaTeX.

This is the inverse of the `text` printer, so its output can be fed straight
back in.

## Debug
```
cargo build
cargo run -- <url> <output_format>
```

## Install
```
cargo install --path .
```

## TODO: Cíl projektu
```
I dream of a large project of my personal songbook. The ultimate goal is to
- Have my personal songs database with chords. Songs should contain metadata, such as name, artist, key, tuning, tempo, used chord diagrams, original version of the song, source website. Then, it should contain songparts, which could be either instrumental (bars, chords), lyrics (verse, chorus, intro, outro, prechorus, bridge) or lilypond blocks
- Have a latex package improving an existing songs package, and implement two classes using my package. 
- Have multiple latex projects, creating separate documents, using my classes. I can choos songs for each of the document.
- Have lilypond files for some songs included. 

- Have a program (either Rust or C++) that can fetch chords from different websites, converting them to my format. It should then be able to print the song to the latex, and other formats.
- Other formats could be: html, some format that could be shown in the Android, iOS or desktop app.
- Possibly GUI in the future. 

Can you help me create some plan to implement this? So far, I have:
- Latex project. It would be good if it could be used in some form. The project has: zubuvzpevnik (implementing the latex package and class), songs (the songs, each in its own tex file, possibly with additional .ly files referenced from the .tex file), scripts (building the latex document, the index, cleanup, songidx.lua script), projects (documents with references to songs, that should be included). I also created different set of songs for tinwhistle (folders songs/chords and songs/tinwhistle) containing songs with just the lilypond file included.

I also have a sample rust program parsing some websites, able to create simple tex file. I still need to process each file manually, because most of the websites have no information about the song tempo, and also, the chord positioning is usually wrong.
```
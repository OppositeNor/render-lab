---
name: new-story-paper
description: The paper variant of a Render Lab story, loaded with `new-story`, for an investigation that demonstrates a published paper's method (a package, packages/paper_<short>/, investigation id paper/<short>). Holds how a paper is read (abstract, introduction, and conclusion for the contributions; the related work and what each does; the method in detail; the whole paper), asking the user for the authors' source code, checking the code against the paper step by step and recording each divergence, the precision standard for claims about a paper, its citation index and APA references, and the story's chapters: Introduction, Related work, Method, Divergence (only with diverging code), Experimentation (measured on this machine, no numbers spoken), and Conclusion with the references. Use when asked to investigate, demonstrate, or tell the story of a paper, or to revise one; for an engine's feature use `new-story-engine`.
---

# A paper's story

This skill is loaded with `new-story`, which holds the process every story shares (the outline, demonstrations,
storyboard, reviews, translation, and build); this one holds what is particular to a story that demonstrates a paper's
method. The package, the port, and the index are `new-investigation`'s, with this skill's precision rules in place of
its engine rules (its step 0 and "Precision" say where).

The paper is the source. The lab implements the method **as the paper describes it**; the authors' code, when the user
provides it, is checked against the paper and its divergences are recorded and narrated, never silently adopted.

## Where it lives

- A package `packages/paper_<short>/` (`paper_restir`), its investigation id `paper/<short>` (the `Engine` it returns
  is the shared group `paper`, "Papers"; `new-investigation`'s `references/code.md`).
- Implementing a method from a paper's text is the lab's own code (MIT, the lab's author), published; the paper is
  cited, never copied: quotes stay short (a phrase the index needs to locate a passage), and its figures are redrawn
  as the lab's demonstrations, never reproduced.
- The authors' code has its own license: read the license before the code (`new-investigation`, step 0). Code with
  no license (a repository or a supplement archive without one) or with a license that prohibits this use is
  **refused**: not read, used, or cited, not even locally. The story then has no Divergence chapter, and the lab
  follows the paper's text alone, with the lab's own choices, said as the lab's, where the text gives no formula.
  Licensed code is **read**, to compare, not ported. Porting from it is allowed only when its license allows
  publishing derived code (then it keeps its copyright, a row in `THIRD_PARTY.md`, and a `[[notice]]`); with a
  license that allows private implementations only, ask the user first and prefer a local package of the optional
  module (AGENTS.md's rules): nothing derived from it leaves the user's machine, and the divergences are described in
  the lab's own words, cited by file and line.
- Ask the user where the PDF and the code are (or read the variables the package's video names); never write a
  location into a file. Keep both read-only.

## Precision for a paper (required)

- **Cited and checked.** Every claim about the paper names its section, page, and the equation, figure, table, or
  algorithm line it rests on, through the source index (`new-investigation`'s `references/sources.md`, "A paper's
  entries"), read from the PDF at the recorded edition. Never narrate from memory, from the abstract alone, from a
  blog, a talk, or a later paper's summary: read the passage and the derivation around it.
- **Said, derived, or the lab's.** Every step the story explains is one of three, and the narration keeps them apart:
  **stated** by the paper (cited); **derived** from what it states (the derivation shown, each step cited); or a
  **choice the lab makes** where the paper leaves a gap (a buffer layout, a random-number generator, a tie-break),
  said as the lab's ("the paper does not say how …; the lab …") and listed in the README's "Simplified" list. A gap is
  never filled with how such systems usually work and narrated as the paper's.
- **This edition.** Claims are about the recorded edition (journal, conference, arXiv version, author's version) and
  its supplementary material; a later erratum or version is recorded with its own citation, and the story says which
  it follows.
- **Numbers as the paper has them.** Candidate counts, neighbour counts, radii, thresholds, clamps, history caps, and
  the order of operations, with the configuration the paper gives them for ("thirty-two candidates in the paper's
  main results"). Results the paper reports are its claims about its own setup (its hardware, scenes, and times).
- **The lab's numbers are measured**, as `new-investigation` says.
- **Mirror, port, and test.** The method is ported (WGSL) from the paper's equations and algorithms and mirrored on
  the CPU; the selftest compares them term by term, plus the properties the paper proves or promises (an estimator's
  expectation, weights that sum to one, a reservoir that keeps each candidate with its stated probability), checked
  statistically where they hold in expectation.
- **Divergences are findings.** Where the authors' code does something the paper does not say, or says otherwise, it
  is recorded with both citations (`references/reading.md`, "The code against the paper"); the lab follows the paper.
- **Related work is cited at its source** when it is at hand (`references/reading.md`, step 2); otherwise it is what
  this paper says of it, cited to this paper and narrated as such ("the paper describes …").
- **Corrections are reported**, as `new-investigation` says.

## Phase 1: Reading the paper

`references/reading.md`: its steps in order (required; the user's process: the abstract, introduction, and conclusion;
the related work; the method; the whole paper; the authors' code against it), and its "Done when"; then the gate. The
method's core equations are taught by `new-story`'s `references/storytelling-formula.md`, each step still stated,
derived, or the lab's, and cited.

## The chapters of a paper's story

Six kinds of chapter, in this order (required); the shared standard (`new-story`'s `references/outline.md`, "The shape
of a story", and every later phase) holds in each.

1. **Introduction** (one chapter). Its first sentences name the paper's authors and title, shown on screen as the
   paper's title card (title, authors, venue, year). Then the problem the paper solves, shown in the lab as a
   comparison the viewer can see (the scene rendered the way the problem leaves it, beside the paper's result at the
   same camera), how the paper solves it in one or two sentences, and its main contributions as a short list on
   screen, each in plain words. Then the shared opening (`new-story`'s outline: what the story teaches, the
   architecture map).
2. **Related work** (one chapter). Each related work the paper discusses, in a sentence or two: what it does and how
   this paper relates to it (builds on it, improves on it, competes with it), its citation on screen. The works the
   method **rests on** are taught in depth, by "Teaching a topic" (`new-story`'s `references/outline.md`), each with a
   demonstration of its own (for ReSTIR: resampled importance sampling and weighted reservoir sampling, the two
   pieces its reservoirs are made of). The rest stay brief; group them by approach rather than listing papers one by
   one.
3. **Method** (any number of chapters). The paper's method, to the shared standard (`new-story`'s outline), one
   mechanism per chapter, in the order the method builds its data.
4. **Divergence** (one chapter, only when the authors' code was provided and diverges from the paper). Each
   divergence that changes what the method computes: the paper's step and the code's, both cited on screen, what the
   difference changes (shown where the lab can show it, as a choice beside the paper's path), and that the lab and the
   story follow the paper. Divergences that change nothing on screen are listed briefly.
5. **Experimentation** (one chapter). Experiments run on **this machine**, at the time the video is recorded: the
   comparisons the paper makes (its method against its baselines at equal time or equal samples, its ablations),
   rebuilt as the package's experiments and shown live (the performance panel, A/B wipes and differences, the
   measurement against a reference; the `experiments` skill). The narration says so plainly ("These are the
   experimentation data run on this current machine.") and **speaks no numbers** (no times, no errors, no ratios,
   neither the lab's nor the paper's): it says what each comparison sets side by side, how to read it, and what to
   look for, and the figures on screen are measured as the frames render. Nothing measured is typed into text.
6. **Conclusion** (one chapter), as `new-story` ends a story: a recap that walks the method again in order, each
   mechanism's contribution shown, the paper's own conclusion (what it claims, the limitations and future work it
   names), and three takeaways. It ends on the **references**: every work the story cites, the paper included, in APA
   style (7th edition), shown on screen from the index's `references` (`new-investigation`'s `references/sources.md`,
   "References").

A chapter's sources card lists the paper's sections and pages.

## Demonstrations of a paper's method

For `new-story`'s Phase 3 (`references/demonstrations.md` there), steps 1 and 2: each structure is shown as the paper
defines it (a reservoir's fields; a candidate list; a neighbour set), with the paper's names and the values it keeps.
The paper's figures say what its authors found worth seeing: references for the lab's own live views. A structure the paper defines on paper only (a probability distribution, an
estimator's weight) gets a view that shows its value per element (a histogram, a plot, a colour per pixel). Where the
authors' code stores a structure differently, the demonstration follows the paper, and the Divergence chapter shows
the code's.

## The fact check

`new-story`'s fact check is `new-investigation`'s step 8 against the PDF at the recorded edition (section, page, and
passage as evidence), plus one more check: each sentence that explains a step is classed as stated, derived, or the lab's
choice, and narrated as that. Divergence claims are checked against the code too, with file:line evidence. The quiz's
right answers are checked the same way.

## Check

The checks are `new-story`'s for the depth of the change, with the paper's: the index rewritten from the PDF
(`python3 packages/paper_<short>/src/paper/<short>/source_index.py`, which asks where it is), and each experiment's
`--dry-run`.

The full build's verification (`tools/video/verify.py`) checks the PDF's SHA-256 against the index's `paper.sha256`,
and the code's commit against `engine.commit` when the index records the authors' code.

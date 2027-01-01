"""Build an investigation's narrated video.

Narration is synthesised per sentence and measured (English with a Piper
voice, Chinese with Qwen3-TTS, speech_zh.py); the storyboard's shot keys are
placed at the words their cues stand before, turned into frame indices, and
written as a timeline, which the viewer plays with the narration. Captions,
chapters, script, and source-reading guide come from the same data. By
default the build stops there; `--video` also records the timeline frame by
frame with `render-lab render`, muxes the video, and verifies it.

    python3 tools/video/build.py --package o3de_lighting [--lang zh-CN] [--video [--resolution 1080p] | --snapshots-only | --verify-only]
    python3 tools/video/build.py --all [--lang zh-CN] [the same options]

`--all` builds every video the packages in packages/ define (each package's
video/video.json), one after another, each in every language it has, English
first (or only in `--lang`); it carries on past a failed build and lists the
results at the end.

The video (`--video`) is 1920 x 1080 unless `--resolution` names another size (720p,
1080p, 1440p, 2160p or 4k, or WIDTHxHEIGHT); the stills and the verification
use the same size, so give `--verify-only` the size the video was built at.

The zh-CN edition speaks its translation in Chinese, with the English
edition's shots, each cue timed to the Chinese words it stands before (zh.py);
its on-screen text, headlines, chapter titles, subtitles, and documents are
Chinese (technical terms stay English). Build the English edition first: the
zh-CN build checks its shots against it and leaves its files as they were. The
tools come from tools/video/setup.sh (`--zh` for the Chinese voice; or the
paths in RENDER_LAB_VIDEO_ENV and its siblings, see config.py).
"""
from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))
from config import LAB, LANGS, Config, Environment, log, parse_resolution, run  # noqa: E402
from storyboard import load_board, validate  # noqa: E402
from locations import describe  # noqa: E402

Json = dict[str, Any]


def reexec_in_environment(env: Environment) -> None:
    """Run under the environment's Python, which has Piper (the Chinese voice runs in a process of its own)."""
    if Path(sys.executable).resolve() == env.python.resolve() or os.environ.get('RENDER_LAB_VIDEO_REEXEC'):
        # Already under the environment's Python (or re-run once): nothing to do.
        return
    if not env.python.exists():
        raise SystemExit(f'no video environment at {env.prefix}; run tools/video/setup.sh (or set RENDER_LAB_VIDEO_ENV)')
    # Mark the re-run, put the environment's tools first on the path, and replace this process with it.
    os.environ['RENDER_LAB_VIDEO_REEXEC'] = '1'
    os.environ['PATH'] = f'{env.prefix / "bin"}{os.pathsep}{os.environ.get("PATH", "")}'
    os.execv(str(env.python), [str(env.python), '-I', __file__, *sys.argv[1:]])


def resolution_arg(value: str) -> tuple[int, int]:
    try:
        return parse_resolution(value)
    except ValueError as e:
        raise argparse.ArgumentTypeError(str(e)) from None


def videos() -> list[tuple[str, list[str]]]:
    """Every video the packages define: its package's name, and its languages
    (English first, then each translation its video.json names)."""
    out = []
    for path in sorted((LAB / 'packages').glob('*/video/video.json')):
        spec = json.loads(path.read_text())
        out.append((path.parent.parent.name, ['en', *[lang for lang in LANGS if lang != 'en' and lang in spec.get('translations', {})]]))
    return out


def build_all(lang: str | None, passed: list[str]) -> None:
    """Builds each video in turn (`--all`), in a build of its own, and lists the results."""
    results = []
    for package, langs in videos():
        for edition in [lang] if lang else langs:
            # Each video in each of its languages, or only the language asked for when the video has it.
            if lang and lang not in langs:
                continue
            log(f'== {package} ({edition})')
            # A build of its own per edition, so one failure does not stop the rest.
            done = subprocess.run([sys.executable, str(Path(__file__).resolve()), '--package', package, '--lang', edition, *passed]).returncode
            results.append((package, edition, done))
    for package, edition, done in results:
        log(f'{"ok" if done == 0 else f"FAILED ({done})"}  {package} ({edition})')
    if not results:
        raise SystemExit('no package in packages/ defines a video' + (f' in {lang}' if lang else ''))
    if any(done for _, _, done in results):
        sys.exit(1)


def arg_parser() -> argparse.ArgumentParser:
    """The command line's options."""
    parser = argparse.ArgumentParser(description=(__doc__ or '').split('\n\n')[0])
    which = parser.add_mutually_exclusive_group(required=True)
    which.add_argument('--package', help='the package whose video to build, e.g. o3de_lighting')
    which.add_argument('--all', action='store_true', help='every video the packages define, each in all its languages (or --lang)')
    parser.add_argument('--package-dir', type=Path, help='the directory of its video/video.json, when not its package in packages/')
    parser.add_argument('--lang', choices=LANGS, help='en (the default) or zh-CN; with --all, only that language')
    parser.add_argument('--resolution', default='1080p', type=resolution_arg, help='frame size: 720p, 1080p (default), 1440p, 2160p, 4k, or WIDTHxHEIGHT')
    parser.add_argument('--video', action='store_true', help='also render the video, mux it, and verify it (without it: narration, timeline, captions, and documents)')
    parser.add_argument('--prepare-only', action='store_true', help='narration, timeline, captions, and documents only: the default, kept for scripts that pass it')
    parser.add_argument('--binary', type=Path, help='use this prebuilt render-lab and its package libraries instead of building')
    parser.add_argument('--cached-audio-only', action='store_true', help='fail if narration or word timings are missing from the cache')
    parser.add_argument('--prepare-dir', type=Path, help='write this investigation\'s timelines and video outputs under this directory')
    parser.add_argument('--snapshots-only', action='store_true', help='prepare, then render beat-midpoint stills for review')
    parser.add_argument('--preview', metavar='BEAT', help='prepare, then render one beat\'s stills (its start and end, each cue and the frame before it, each motion\'s end, the midpoint) into build/preview/BEAT, with index.json saying why each was taken (explain.py)')
    parser.add_argument('--skip-render', action='store_true', help='reuse the rendered video.mp4')
    parser.add_argument('--verify-only', action='store_true')
    parser.add_argument('--frames', help='render only START:END (testing; the result is not a complete video)')
    parser.add_argument('--encoder', default='auto', choices=['auto', 'nvenc', 'x264'], help='the H.264 encoder: auto (the default; NVENC, the GPU\'s video encoder, when FFmpeg can use it, else x264), nvenc, or x264')
    parser.add_argument('--jobs', type=int, default=1, help='render in this many parallel ranges, joined into one video (GPU; each takes about 1.1 GB RAM, 1.4 GB for its FFmpeg, and 1.7 GB of video memory)')
    parser.add_argument('--tts-device', default='auto', choices=['auto', 'cuda', 'cpu'])
    parser.add_argument('--listing-style', default='blocks', choices=['blocks', 'text'], help='how the code panel draws pseudo-code listings: blocks (the default) or text')
    return parser


def build_every_video(parser: argparse.ArgumentParser, args: argparse.Namespace) -> None:
    """`--all`: every package's video, each built with the options given here but the choice of video and language."""
    if args.prepare_dir:
        parser.error('--prepare-dir names one investigation\'s output directory; it does not go with --all')
    if args.package_dir:
        parser.error('--package-dir names one video; it does not go with --all')
    passed, skip = [], False
    for a in sys.argv[1:]:
        # Pass every option on, but `--all` and `--lang` (with its value), which each build gets its own of.
        if skip:
            skip = False
        elif a == '--all':
            pass
        elif a == '--lang':
            skip = True
        elif not a.startswith('--lang='):
            passed.append(a)
    build_all(args.lang, passed)


def render_preview(cfg: Config, env: Environment, binary: Path, timeline: tuple[Json, Json], args: argparse.Namespace) -> None:
    """`--preview BEAT`: one beat's stills (each cue and the frame before it, each motion's end, the midpoint) in
    build/preview/BEAT, with index.json saying why each was taken."""
    import explain
    import outputs
    tl, provenance = timeline
    if not any(beat['id'] == args.preview for beat in tl['beats']):
        raise SystemExit(f'no beat {args.preview!r} in {cfg.investigation} ({cfg.lang})')
    frames = explain.preview_frames(tl, provenance['keys'], args.preview)
    directory = cfg.build() / 'preview' / args.preview
    if directory.exists():
        shutil.rmtree(directory)
    explain.write_preview_index(directory, frames)
    run(outputs.lab(binary, cfg, 'render', '--timeline', cfg.timeline(), '--resolution', f'{args.resolution[0]}x{args.resolution[1]}', '--snapshot', ','.join(str(f) for f, _ in frames),
                    '--snapshot-dir', directory, '--ffmpeg', env.ffmpeg), cfg.build() / 'logs' / 'preview.log')
    log(f'Preview of {args.preview}: {len(frames)} stills in {directory} (index.json says why each)')


def speak(cfg: Config, env: Environment, board: Json, args: argparse.Namespace) -> Any:
    """Every sentence spoken in the edition's language and measured: English by Piper, Chinese by its own voice
    (speech_zh.py), whose pace then scales the chapters' budgets."""
    import narration
    import timeline as timing
    sentences = timing.all_sentences(board)
    if not cfg.zh():
        device, reason = narration.select_device(env, args.tts_device)
        log(f'Narration device: {device} ({reason}).')
        return narration.synthesize(cfg, env, device, sentences, cached_only=args.cached_audio_only)
    import speech_zh
    durations = speech_zh.synthesize(cfg, env, args.tts_device, sentences, cached_only=args.cached_audio_only)
    # Chinese takes its own time to say the same: the chapters' budgets follow its pace.
    speed = speech_zh.pace(cfg, sentences, durations)
    speech_zh.fit_budgets(cfg, board, speed)
    log(f'Chinese narration: {speed:.3f} times the English speech; chapter budgets scaled to it.')
    return durations


def main() -> None:
    parser = arg_parser()
    args = parser.parse_args()
    # The render's own options need the render.
    rendering = [o for o, given in (('--frames', args.frames), ('--skip-render', args.skip_render), ('--jobs', args.jobs != 1)) if given]
    if rendering and not args.video:
        parser.error(f'{", ".join(rendering)} only goes with --video')
    if args.video and args.prepare_only:
        parser.error('--prepare-only stops before the video; it does not go with --video')
    if args.all:
        build_every_video(parser, args)
        return
    args.lang = args.lang or 'en'
    env = Environment()
    reexec_in_environment(env)

    import outputs
    import verify as checks
    cfg = Config.load(args.package, args.lang, args.package_dir)
    cfg.prepared_root = args.prepare_dir.resolve() if args.prepare_dir else None
    cfg.listing_style = args.listing_style
    build = cfg.build()
    for d in (build, build / 'logs'):
        d.mkdir(parents=True, exist_ok=True)
    if cfg.zh() and not args.verify_only:
        # The zh-CN edition's shots are checked against the English edition's, so it is built first.
        if not cfg.timeline('en').exists():
            raise SystemExit('build the English edition first: the zh-CN edition is checked against its shots')
        (build / 'english-checksums.json').write_text(json.dumps(checks.english_checksums(cfg), indent=1) + '\n')
    # The storyboard's Lamlet regions are expanded by the lab's own interpreter (lamlet.py), so build it first.
    import lamlet
    if args.binary:
        # A prebuilt binary is used as it is, instead of building this checkout's.
        lamlet.BINARY = args.binary.resolve()
        binary = lamlet.command()
    else:
        binary = outputs.cargo_build(cfg)
    # Cargo has released its artifact lock. Hold it again while the lab renders.
    lock = LAB / 'target/release/.cargo-lock'
    if (args.preview and args.binary and args.prepare_dir and args.cached_audio_only
            and os.environ.get('RENDER_LAB_PREVIEW_LOCK') == str(lock)):
        # The MCP worker's parent holds this lock for the entire preview.
        build_video(cfg, env, args, binary, build)
        return
    lock.parent.mkdir(parents=True, exist_ok=True)
    with lock.open('a+b') as handle:
        if os.name == 'nt':
            import msvcrt
            import time
            handle.seek(0)
            while True:
                try:
                    msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
                    break
                except PermissionError:
                    time.sleep(0.1)
        else:
            import fcntl
            fcntl.flock(handle, fcntl.LOCK_EX)
        build_video(cfg, env, args, binary, build)


def build_video(cfg: Config, env: Environment, args: argparse.Namespace, binary: Path, build: Path) -> None:
    import outputs
    import timeline as timing
    import verify as checks
    board = load_board(cfg)
    import preflight
    preflight_report = preflight.check(cfg, board)
    for diagnostic in preflight_report['diagnostics']:
        log(f'{describe(diagnostic)}: {diagnostic["severity"]}: {diagnostic["message"]} [{diagnostic["code"]}]')
    index = json.loads(cfg.source_index.read_text())
    validate(cfg, board, index)
    if args.verify_only:
        # `--verify-only` checks the outputs a previous build left (with the budgets it fitted), and stops there.
        if cfg.zh():
            import speech_zh
            speech_zh.load_budgets(cfg, board)
        tl = json.loads(cfg.timeline().read_text())
        plans = {int(k): v for k, v in json.loads((build / 'chapter-plans.json').read_text()).items()}
        sys.exit(0 if checks.verify(cfg, env, board, index, tl, plans, args.resolution) else 1)

    # Speak and measure every sentence (in the edition's language), then place them on the timeline.
    durations = speak(cfg, env, board, args)
    tl, placements, cues, plans = timing.build_timeline(board, durations, cfg)
    # The budgets, now that speech is measured and before anything is written or rendered: a chapter more than
    # BUDGET_TOLERANCE from its budget would fail the video's verification after the render.
    budget = timing.budget_rows(tl, board, plans)
    for r in budget:
        over = f', narration alone over by {r["over"]:.1f} s' if r['over'] > 0 else ''
        log(f'  {r["chapter"]:02d} {r["title"]}: {r["seconds"]:.1f} s (budget {r["target"]}, natural {r["natural"]:.1f}{over})')
    outside = [r for r in budget if not r['within']]
    if outside:
        raise SystemExit('chapters outside their budget by more than {:.0%}: {}'.format(timing.BUDGET_TOLERANCE, '; '.join(
            f'{r["chapter"]:02d} {r["seconds"]:.1f} s for {r["target"]} s ({r["deviation"]:+.1%}, natural {r["natural"]:.1f} s)' for r in outside)))
    provenance = preflight.check_timeline(cfg, tl)
    cfg.timeline_dir().mkdir(parents=True, exist_ok=True)
    cfg.timeline().write_text(json.dumps(tl, indent=1, ensure_ascii=False) + '\n')
    cfg.timeline().with_suffix('.provenance.json').write_text(json.dumps(provenance, indent=1, ensure_ascii=False) + '\n')
    (build / 'chapter-plans.json').write_text(json.dumps(plans, indent=1) + '\n')
    log(f'Timeline: {tl["totalFrames"]} frames, {tl["totalFrames"] / tl["fps"] / 60:.2f} min, {len(tl["beats"])} beats, {len(tl["keys"])} keys.')
    if '{ FORMULA(' in cfg.timeline().read_text():
        # The lab typesets them; check each against its limits before anything is rendered.
        run([binary, 'formulas', '--check', cfg.timeline()], build / 'logs' / 'formulas.log')
        log('Formulas: each typesets within the lab\'s limits.')
    outputs.write_audio(cfg, placements, tl['totalFrames'], tl['fps'])
    outputs.write_captions(cfg, cues)
    outputs.write_chapters(cfg, board, tl)
    outputs.write_script(cfg, board, index, tl)
    outputs.write_guide(cfg, board, index, tl)
    outputs.write_preview(cfg, board, tl)
    outputs.write_notice(cfg)
    if args.preview:
        render_preview(cfg, env, binary, (tl, provenance), args)
        return
    if args.snapshots_only:
        outputs.snapshots(cfg, env, binary, tl, args.resolution)
        log(f'Snapshots in {build / "snapshots"}')
        return
    if not args.video:
        # Without `--video` the build stops once the outputs the viewer plays are written.
        log(f'Narration and timeline written (the video: --video): {cfg.timeline()}')
        return
    if not args.skip_render:
        outputs.render_video(cfg, env, binary, args.frames, args.resolution, args.jobs, args.encoder)
    if args.frames:
        log('Partial render finished; skipping the mux and the verification.')
        return
    # A whole render: mux the video, take the stills, run the selftest on the timeline, and verify.
    outputs.mux(cfg, env)
    outputs.snapshots(cfg, env, binary, tl, args.resolution)
    log('Running render-lab selftest with the timeline.')
    if (build / 'selftest').exists():
        shutil.rmtree(build / 'selftest')
    try:
        run(outputs.lab(binary, cfg, 'selftest', '--report', build / 'selftest-report.json', '--timeline', cfg.timeline(), '--work-dir', build / 'selftest', '--ffmpeg', env.ffmpeg),
            build / 'logs' / 'selftest.log')
    except RuntimeError as e:
        log(f'selftest failed: {str(e)[:400]}')
    if not checks.verify(cfg, env, board, index, tl, plans, args.resolution):
        sys.exit(1)


if __name__ == '__main__':
    main()

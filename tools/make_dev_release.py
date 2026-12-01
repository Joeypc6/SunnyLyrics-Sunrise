"""Make the Dev ba1f24e release copy of Sunny Lyrics (the registry's pin) from this folder.

The source here follows Sunrise main (54595dff31). The registry builds on Dev ba1f24e, whose SDK lacks posed world
text (sunrise#6173), scaled name tags (#6143) and #6898's screen-hook changes. This copies the mod to DEST and turns
those parts back to the Dev API: the Scene style draws its rows as name tags (as it did before #6347), the two screen
input hooks take `&dyn ClientHost`, buttons keep `.label`. Everything else (the HUD's one-string rows in the mod font,
the lookups, parties) is the same code.

    python tools/make_dev_release.py DEST

DEST is replaced except for its .git, .github and docs folders. The Dev SDK comes from .sunrise-old/ (pinned ba1f24e).
"""
import pathlib
import re
import shutil
import sys

DEV_PIN = "ba1f24e4ad41246b558230aa665539dc768b1287"
HERE = pathlib.Path(__file__).resolve().parent.parent
SKIP = {"target", ".sunrise", ".sunrise-old", "__pycache__", ".git", "STATUS.md"}


def edit(path: pathlib.Path, pairs, count_check=True):
    s = path.read_text(encoding="utf-8")
    for old, new in pairs:
        if isinstance(old, re.Pattern):
            s, n = old.subn(new, s)
        else:
            n = s.count(old)
            s = s.replace(old, new)
        if count_check and n == 0:
            raise SystemExit(f"{path.name}: nothing matched {old!r}")
    path.write_text(s, encoding="utf-8", newline="")


def main():
    dest = pathlib.Path(sys.argv[1]).resolve()
    dest.mkdir(parents=True, exist_ok=True)
    for p in dest.iterdir():
        # Kept: the repo itself, the release workflow, and the home page and README images (edited in the repo).
        if p.name not in (".git", ".github", "docs"):
            shutil.rmtree(p) if p.is_dir() else p.unlink()
    for p in HERE.iterdir():
        if p.name in SKIP:
            continue
        if p.is_dir():
            shutil.copytree(p, dest / p.name, ignore=shutil.ignore_patterns(*SKIP))
        else:
            shutil.copy2(p, dest / p.name)
    shutil.copytree(HERE / ".sunrise-old", dest / ".sunrise")
    # The listing's page and screenshots live beside the manifest in a release.
    page = HERE.parent / "release-page"
    if page.is_dir():
        for p in page.iterdir():
            if p.name == "docs":
                continue
            (shutil.copytree(p, dest / p.name) if p.is_dir() else shutil.copy2(p, dest / p.name))

    src = dest / "src"
    edit(dest / "sunrise-mod.toml", [(re.compile(r'^sunrise = "[0-9a-f]+"', re.M), f'sunrise = "{DEV_PIN}"')])
    # #6898 reversed: the screen input hooks take &dyn ClientHost, ButtonState keeps `.label`.
    edit(src / "lib.rs", [(re.compile(r"(fn screen_(?:key|char|mouse)_[a-z_]+_(?:pre|post)\(&self, _?host: )&mut dyn ClientHost"),
                           r"\1&dyn ClientHost")])
    edit(src / "game" / "panel.rs", [("s.message = Text::literal", "s.label = Text::literal")])
    # Dev's create_dynamic_texture has no mip-level count.
    edit(src / "game" / "art.rs", [("create_dynamic_texture(&id, ART_SIZE, ART_SIZE, 1, art)", "create_dynamic_texture(&id, ART_SIZE, ART_SIZE, art)")])
    # No posed world text (#6173) or scaled name tags (#6143) on Dev: the Scene rows go back to name tags.
    edit(src / "game" / "scene.rs", [
        ("#[cfg(not(any(all(), all())))]", "#[cfg(not(any()))]"),
        ("#[cfg(any(all(), all()))]", "#[cfg(any())]"),
        ("    let o = o.with_scale(_px as f32);\n", ""),
        ("            {\n                posed_row(d, [l_at[0], y, l_at[2]], right, l.back, l.px, row, show, l.colour, a, glow_level);\n"
         "                continue;\n            }\n", ""),
        ("#[allow(clippy::too_many_arguments)]\nfn posed_row(", "#[cfg(any())]\n#[allow(clippy::too_many_arguments)]\nfn posed_row("),
        ("type Pieces =", "#[cfg(any())]\ntype Pieces ="),
        ("static PIECES:", "#[cfg(any())]\nstatic PIECES:"),
        ("fn row_pieces(", "#[cfg(any())]\nfn row_pieces("),
    ])
    (dest / ".gitignore").write_text("/target/\n/.sunrise*/\n*.smod\n__pycache__/\n", encoding="utf-8", newline="\n")
    print("dev release copy in", dest)


if __name__ == "__main__":
    main()

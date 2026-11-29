"""Turn on the code for Sunrise APIs once the pinned SDK has them.

`--cfg` flags don't reach the launcher's native-build (it recompiles the .smod from source), so the switch is in the
source: this rewrites the cfg gates in src/ for the APIs named on the command line.

    python tools/enable_new_apis.py posed_text nametag_scale

posed_text     sunrise#6173 / PR #6347: WorldDrawContext::text (posed, outlined, glowing world text)
nametag_scale  sunrise#6143 / PR #6192: NameTagOptions::with_scale

Both are on Sunrise main from Rollup 243 (cc55cfec74). Run it once after repinning onto a base that has them, then
build: the build fails loudly if the SDK lacks an API.
"""
import pathlib
import re
import sys

SRC = pathlib.Path(__file__).resolve().parent.parent / "src"
KNOWN = {"posed_text", "nametag_scale"}
BARE_ON = re.compile(r"[ \t]*#\[cfg\(all\(\)\)\]\r?\n")


def enable(text: str, names: set) -> str:
    out = []
    for line in text.splitlines(keepends=True):
        # Only cfg attributes change (comments keep the flag names): a turned-on flag becomes `all()`.
        if "#[cfg" in line:
            for name in names:
                line = re.sub(r"\bsunnylyrics_" + name + r"\b", "all()", line)
            # A bare #[cfg(all())] is always on: drop the line.
            if BARE_ON.fullmatch(line):
                continue
        out.append(line)
    return "".join(out)


def main() -> int:
    names = set(sys.argv[1:])
    if not names or not names <= KNOWN:
        print(__doc__)
        return 2
    changed = []
    for p in SRC.rglob("*.rs"):
        with open(p, encoding="utf-8", newline="") as f:
            s = f.read()
        t = enable(s, names)
        if t != s:
            p.write_text(t, encoding="utf-8", newline="")
            changed.append(str(p.relative_to(SRC.parent)))
    print("changed:", ", ".join(changed) or "nothing")
    return 0


if __name__ == "__main__":
    sys.exit(main())

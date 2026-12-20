"""Build Musea's GitHub-compatible update index from the signed release files."""
import hashlib
import json
from pathlib import Path
import sys


def manifest(tag, notes, paths):
    assets = []
    for path in paths:
        with path.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        assets.append(dict(name=path.name, state="uploaded", size=path.stat().st_size,
                           digest=f"sha256:{digest}"))
    return dict(tag_name=tag, draft=False, prerelease=False, body=notes.strip(), assets=assets)


if __name__ == "__main__":
    tag, notes, *files = sys.argv[1:]
    print(json.dumps(manifest(tag, Path(notes).read_text(encoding="utf-8"), map(Path, files)),
                     ensure_ascii=False, indent=2))

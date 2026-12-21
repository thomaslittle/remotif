# Pinned CleanYourTV source evidence

Selective import from [Gathin23/cleanyourtv](https://github.com/Gathin23/cleanyourtv),
frozen at commit `2dddc26058c59f5b308a4064d20b17be1346b105`
(committer date `2026-12-17T04:28:31Z`). Refresh always uses this commit, even
if the upstream default branch moves. The exact upstream `LICENSE` is bundled:
MIT, copyright (c) 2026 Gathin, including its original additional font notice.
No font or other asset is imported.

The 552 source directory IDs identify upstream reports, **not supported TVs**.
Titles are copied conservatively from the first meaningful source comment, or
fall back to the directory ID. They are source labels, not verified device
identities or Remotif compatibility claims. All original comments, blank lines,
disabled lines, package lines and line endings are preserved in the JSON `text`
string. Comments are essential evidence: they can contain exceptions, cautions,
uncertainty and reasons for leaving a package enabled.

This is read-only evidence. Do not interpret active package lines as
recommendations, parse this catalog into executable package policy, or feed its
text to a shell, package manager, ADB operation or upstream script. No device
access, permissions, security grants or compatibility verification is implied.
Remotif's reviewed cleanup policy remains separate. This directory is source
provenance, not a second adoption inventory; see
`docs/cleanyourtv-delta.md` for adoption decisions.

## Reader interface

`catalog.json` is UTF-8 JSON, schema version 1, with this stable shape:

```text
{
  schema_version: 1,
  upstream: { repository: string, commit: string, commit_date: string },
  evidence_only: true,
  license: { path: "LICENSE", git_blob_sha: string, sha256: string },
  profiles: [{
    id: string,
    title: string,
    source: string,
    path: string,
    git_blob_sha: string,
    sha256: string,
    text: string
  }]
}
```

`profiles` is sorted by unique `id`. `path` is the original
`examples/<id>/debloat.txt` path, and `source` is its immutable GitHub blob URL.
`git_blob_sha` is the Git SHA-1 of `blob <byte-length>\0<original-bytes>`;
`sha256` is the SHA-256 of the original bytes. Re-encoding `text` as UTF-8
reproduces those bytes exactly. Readers such as `tvadb::knowledge` can deserialize
these fields directly, display full `text` as read-only source evidence and link
to `source`. No package-action list, invented device fields or verification flags
are supplied. Unknown top-level metadata may be ignored by readers.

`trees.json` contains complete, sorted recursive Git trees for all four commits,
including directories, blobs and any submodules. Each snapshot contains
`commit`, `commit_date`, `tree_sha`, and `entries` with `path`, `mode`, `type`,
and `sha`. The generator reconstructs every Git tree hash and checks the root
against constants pinned in the generator.

`delta-<baseline>.json` contains `schema_version`, `repository`, `baseline`,
`from_commit`, `to_commit`, `comparison`, `counts`, and sorted `added`,
`modified`, `removed` arrays. Each entry has `path` and applicable `before` /
`after` objects with `mode`, `type`, `sha`. Counts compare **all non-directory
tree entries** (including scripts, APKs, assets, themes and addons as metadata
only). Renames appear as remove/add; mode or type changes count as modified.
No GitHub compare endpoint or its 300-file cap is involved, and none of those
other upstream file contents are vendored.

| Baseline | Commit | Added | Modified | Removed |
| --- | --- | ---: | ---: | ---: |
| Original | `19f3c224fe68843cb2ff0df3157b81622bbe1266` | 877 | 28 | 2 |
| Later profile baseline | `f2a336a62965832daad607fa288e1d8f1de528d4` | 638 | 115 | 4 |
| Release | `0bb7f7edbf53349c7975a29495515453ed850526` | 310 | 110 | 1 |

## Reproduction and verification

From the repository root, with Python 3.9+ and its standard library:

```console
python scripts/sync-cleanyourtv.py --check
python scripts/sync-cleanyourtv.py --refresh
```

`--check` reads only the bundled files. It makes no network, subprocess or
device calls. It checks canonical JSON, pinned provenance, complete report
coverage, ordering, each report's two hashes, the exact bundled license hash,
all recursive Git tree hashes and every delta entry/count. The JSON files use
compact deterministic encoding with one final LF; `.gitattributes` preserves
their bytes and the license bytes across host platforms.

`--refresh` is the explicit network operation. It fetches the four commit/tree
objects and the 552 report blobs plus license from the official GitHub API.
If a recursive API response is truncated it walks every subtree individually.
It verifies Git blob hashes before decoding report text as strict UTF-8,
checks the resulting artifacts before writing them, and replaces each output
via a temporary file. It never fetches or executes upstream scripts, APKs,
assets, themes or addons. The generator itself is local Remotif tooling.

Default refresh concurrency is six report requests, bounded by `--workers 1..8`.
Each request has a 45-second timeout and up to four attempts with bounded
backoff. `--api-client auto` uses `gh api` when installed (with authentication
managed privately by gh), otherwise the unauthenticated public API through
`urllib`; either can be selected explicitly. Public API rate limits may prevent
an unauthenticated refresh. This script never reads credential stores or token
environment variables and never prints API response bodies or authentication
details. Changing the pinned source requires a deliberate code/provenance
update, not resolving a moving branch name.

#!/usr/bin/env python3
"""Reproduce pinned, read-only CleanYourTV evidence; --check is strictly offline."""

import argparse
import base64
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time
import urllib.request


REPOSITORY = "Gathin23/cleanyourtv"
TARGET = "2dddc26058c59f5b308a4064d20b17be1346b105"
DATE = "2026-12-17T04:28:31Z"
BASELINES = {
    "original": "19f3c224fe68843cb2ff0df3157b81622bbe1266",
    "later-profile": "f2a336a62965832daad607fa288e1d8f1de528d4",
    "release": "0bb7f7edbf53349c7975a29495515453ed850526",
}
TREE_SHAS = {
    "original": "c9bfb7b105fd557595601dd51d706e4c35f945e5",
    "later-profile": "07160ff5652d35ce5dabe3bf496598ab1d089ed3",
    "release": "949ceb52af1cb04cf086424ac44af67adeadf058",
    "target": "301fa1f8d417c10b60a2a959882d54220067a901",
}
ROOT = Path(__file__).resolve().parents[1] / "schema/upstream/cleanyourtv"
PROFILE = re.compile(r"examples/([^/]+)/debloat\.txt\Z")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def git_hash(kind, data):
    return hashlib.sha1(kind.encode() + b" " + str(len(data)).encode() + b"\0" + data).hexdigest()


def dump(data):
    return (json.dumps(data, ensure_ascii=False, separators=(",", ":")) + "\n").encode("utf-8")


def upstream():
    return {"repository": REPOSITORY, "commit": TARGET, "commit_date": DATE}


def title(text, fallback):
    # Only source comments can supply a title; package lines are never interpreted.
    for line in text.splitlines():
        if not line.lstrip().startswith("#"):
            continue
        header = line.lstrip()[1:].strip().strip("#=-* ").strip()
        if (header and len(header) <= 160 and any(c.isalpha() for c in header)
                and not re.match(r"(?:https?://|[a-z][\w]*\.[\w.]+\s*$)", header)):
            return header
    return fallback


class Api:
    def __init__(self, client):
        self.client = client

    def get(self, endpoint):
        # Fixed public repository and API routes only. gh handles its own auth;
        # this script never reads tokens, credential files or environment secrets.
        require(endpoint.startswith(("git/commits/", "git/trees/", "git/blobs/")), "invalid API route")
        route = "repos/" + REPOSITORY + "/" + endpoint
        for attempt in range(4):
            try:
                if self.client == "gh":
                    result = subprocess.run(["gh", "api", route], stdout=subprocess.PIPE,
                                            stderr=subprocess.PIPE, timeout=45, check=False)
                    require(result.returncode == 0, "GitHub API request failed: " + endpoint)
                    return json.loads(result.stdout)
                request = urllib.request.Request("https://api.github.com/" + route,
                    headers={"Accept": "application/vnd.github+json", "User-Agent": "remotif-evidence-sync"})
                with urllib.request.urlopen(request, timeout=45) as response:
                    return json.load(response)
            except (OSError, ValueError, subprocess.TimeoutExpired):
                if attempt == 3:
                    raise RuntimeError("GitHub API request failed after four attempts: " + endpoint) from None
                time.sleep(2 ** attempt)

    def blob(self, sha):
        blob = self.get("git/blobs/" + sha)
        require(blob.get("encoding") == "base64", "unexpected blob encoding")
        data = base64.b64decode(blob["content"])
        require(blob["sha"] == sha and git_hash("blob", data) == sha, "Git blob hash mismatch")
        return data

    def tree(self, commit):
        metadata = self.get("git/commits/" + commit)
        require(metadata["sha"] == commit, "commit mismatch")
        root_sha = metadata["tree"]["sha"]
        result = self.get("git/trees/" + root_sha + "?recursive=1")
        if result.get("truncated"):
            entries = []

            def walk(sha, prefix=""):
                part = self.get("git/trees/" + sha)
                require(not part.get("truncated"), "truncated nonrecursive tree")
                for entry in part["tree"]:
                    item = {key: entry[key] for key in ("path", "mode", "type", "sha")}
                    item["path"] = prefix + item["path"]
                    entries.append(item)
                    if item["type"] == "tree":
                        walk(item["sha"], item["path"] + "/")

            walk(root_sha)
        else:
            entries = [{key: entry[key] for key in ("path", "mode", "type", "sha")}
                       for entry in result["tree"]]
        snapshot = {"commit": commit, "commit_date": metadata["committer"]["date"],
                    "tree_sha": root_sha, "entries": sorted(entries, key=lambda item: item["path"])}
        verify_tree(snapshot)
        return snapshot


def verify_tree(snapshot):
    entries = snapshot["entries"]
    require(entries == sorted(entries, key=lambda item: item["path"]), "unsorted tree")
    indexed = {entry["path"]: entry for entry in entries}
    require(len(indexed) == len(entries), "duplicate tree path")
    children = {"": []}
    for entry in entries:
        path = entry["path"]
        require(path and not path.startswith("/") and all(p not in ("", ".", "..") for p in path.split("/")), "invalid tree path")
        require(entry["type"] in ("blob", "tree", "commit"), "invalid tree entry type")
        parent, _, name = path.rpartition("/")
        require(not parent or indexed.get(parent, {}).get("type") == "tree", "missing parent tree")
        children.setdefault(parent, []).append((name, entry))
        if entry["type"] == "tree":
            children.setdefault(path, [])
    for path, members in children.items():
        members.sort(key=lambda pair: (pair[0] + ("/" if pair[1]["type"] == "tree" else "")).encode("utf-8"))
        content = b"".join(entry["mode"].lstrip("0").encode() + b" " + name.encode("utf-8")
                           + b"\0" + bytes.fromhex(entry["sha"]) for name, entry in members)
        expected = indexed[path]["sha"] if path else snapshot["tree_sha"]
        require(git_hash("tree", content) == expected, "Git tree hash mismatch: " + path)


def leaves(snapshot):
    return {entry["path"]: {key: entry[key] for key in ("mode", "type", "sha")}
            for entry in snapshot["entries"] if entry["type"] != "tree"}


def delta(name, before, after):
    old, new = leaves(before), leaves(after)
    added = [{"path": path, "after": new[path]} for path in sorted(new.keys() - old.keys())]
    removed = [{"path": path, "before": old[path]} for path in sorted(old.keys() - new.keys())]
    modified = [{"path": path, "before": old[path], "after": new[path]}
                for path in sorted(old.keys() & new.keys()) if old[path] != new[path]]
    return {"schema_version": 1, "repository": REPOSITORY, "baseline": name,
            "from_commit": before["commit"], "to_commit": after["commit"],
            "comparison": "complete recursive Git tree leaves; renames are remove/add",
            "counts": {"added": len(added), "modified": len(modified), "removed": len(removed)},
            "added": added, "modified": modified, "removed": removed}


def refresh(api, workers):
    snapshots = {name: api.tree(sha) for name, sha in {**BASELINES, "target": TARGET}.items()}
    target = snapshots["target"]
    require(target["commit_date"] == DATE, "frozen commit date mismatch")
    files = leaves(target)
    paths = sorted(path for path in files if PROFILE.fullmatch(path))
    require(len(paths) == 552, "unexpected report count: " + str(len(paths)))
    license_path = "LICENSE"
    license_bytes = api.blob(files[license_path]["sha"])

    def profile(path):
        data = api.blob(files[path]["sha"])
        text = data.decode("utf-8")  # No newline normalization or loss of comments.
        profile_id = PROFILE.fullmatch(path).group(1)
        return {"id": profile_id, "title": title(text, profile_id),
                "source": f"https://github.com/{REPOSITORY}/blob/{TARGET}/{path}",
                "path": path, "git_blob_sha": files[path]["sha"], "sha256": digest(data), "text": text}

    with ThreadPoolExecutor(max_workers=workers) as pool:
        profiles = sorted(pool.map(profile, paths), key=lambda item: item["id"])
    catalog = {"schema_version": 1, "upstream": upstream(), "evidence_only": True,
               "license": {"path": license_path, "git_blob_sha": files[license_path]["sha"],
                           "sha256": digest(license_bytes)}, "profiles": profiles}
    outputs = {"catalog.json": dump(catalog), "trees.json": dump({"schema_version": 1,
               "repository": REPOSITORY, "snapshots": snapshots}), "LICENSE": license_bytes}
    for name in BASELINES:
        manifest = delta(name, snapshots[name], target)
        outputs[f"delta-{name}.json"] = dump(manifest)
    # Validate everything before replacing any bundled file.
    verify(outputs)
    ROOT.mkdir(parents=True, exist_ok=True)
    for name, data in outputs.items():
        temporary = ROOT / (name + ".tmp")
        temporary.write_bytes(data)
        temporary.replace(ROOT / name)


def verify(outputs):
    def read(name):
        value = json.loads(outputs[name])
        require(dump(value) == outputs[name], "noncanonical JSON: " + name)
        return value

    catalog, trees = read("catalog.json"), read("trees.json")
    require(catalog["schema_version"] == 1 and catalog["upstream"] == upstream()
            and catalog["evidence_only"] is True, "catalog provenance mismatch")
    require(trees["schema_version"] == 1 and trees["repository"] == REPOSITORY, "tree provenance mismatch")
    snapshots = trees["snapshots"]
    require(set(snapshots) == set(BASELINES) | {"target"}, "snapshot set mismatch")
    for name, sha in {**BASELINES, "target": TARGET}.items():
        require(snapshots[name]["commit"] == sha, "snapshot commit mismatch")
        require(snapshots[name]["tree_sha"] == TREE_SHAS[name], "pinned root tree mismatch")
        verify_tree(snapshots[name])
    target = snapshots["target"]
    require(target["commit_date"] == DATE, "target date mismatch")
    files = leaves(target)
    license_bytes = outputs["LICENSE"]
    require(catalog["license"] == {"path": "LICENSE", "git_blob_sha": files["LICENSE"]["sha"],
            "sha256": digest(license_bytes)}, "license metadata mismatch")
    require(git_hash("blob", license_bytes) == files["LICENSE"]["sha"], "license Git hash mismatch")
    require(b"MIT License" in license_bytes, "expected upstream MIT license")
    profiles = catalog["profiles"]
    require(len(profiles) == 552, "unexpected report count")
    require(profiles == sorted(profiles, key=lambda item: item["id"]), "unsorted profiles")
    require(len({p["id"] for p in profiles}) == len(profiles), "duplicate profile id")
    require({p["path"] for p in profiles} == {p for p in files if PROFILE.fullmatch(p)}, "incomplete report set")
    for item in profiles:
        path, data = item["path"], item["text"].encode("utf-8")
        require(set(item) == {"id", "title", "source", "path", "git_blob_sha", "sha256", "text"}, "unexpected profile fields")
        require(PROFILE.fullmatch(path).group(1) == item["id"], "profile id mismatch")
        require(item["title"] == title(item["text"], item["id"]), "profile title mismatch")
        require(item["source"] == f"https://github.com/{REPOSITORY}/blob/{TARGET}/{path}", "source mismatch")
        require(item["git_blob_sha"] == files[path]["sha"] == git_hash("blob", data), "profile Git hash mismatch: " + path)
        require(item["sha256"] == digest(data), "profile SHA256 mismatch: " + path)
    for name in BASELINES:
        manifest = read(f"delta-{name}.json")
        require(manifest == delta(name, snapshots[name], target), "delta mismatch: " + name)
    return catalog, snapshots


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--check", action="store_true", help="verify bundled evidence offline; no subprocess/network/device access")
    action.add_argument("--refresh", action="store_true", help="explicitly fetch the fixed upstream commits via GitHub API")
    parser.add_argument("--workers", type=int, choices=range(1, 9), default=6, metavar="1..8")
    parser.add_argument("--api-client", choices=("auto", "gh", "urllib"), default="auto",
                        help="refresh only: gh auth if installed, otherwise unauthenticated public API")
    args = parser.parse_args()
    if args.refresh:
        client = args.api_client
        if client == "auto":
            client = "gh" if shutil.which("gh") else "urllib"
        refresh(Api(client), args.workers)
    names = ["catalog.json", "trees.json", "LICENSE"] + [f"delta-{name}.json" for name in BASELINES]
    catalog, snapshots = verify({name: (ROOT / name).read_bytes() for name in names})
    print(f"Verified {len(catalog['profiles'])} complete reports at {TARGET}; catalog {(ROOT / 'catalog.json').stat().st_size} bytes")
    for name in BASELINES:
        print(name + ": " + json.dumps(delta(name, snapshots[name], snapshots['target'])["counts"], sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError, RuntimeError) as error:
        print("Evidence verification failed: " + str(error), file=sys.stderr)
        sys.exit(1)

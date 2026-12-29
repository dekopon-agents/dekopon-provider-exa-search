"""Check the search-only example with a local copy of the v0.8.0 component."""

import hashlib
import json
import os
from pathlib import Path
import secrets
import subprocess
import sys
import tempfile

example = Path(__file__).resolve().parent
digest = "fb463d3b3e6cb3aba3f8993aa333c470b317c050f110b55324c1e79fb878098a"
if len(sys.argv) != 2:
    sys.exit("Usage: python3 check.py PATH/TO/exa-search-provider.wasm")
component = Path(sys.argv[1]).read_bytes()
if hashlib.sha256(component).hexdigest() != digest:
    sys.exit("Expected exa-search-provider.wasm from v0.8.0")

os.umask(0o077)
with tempfile.TemporaryDirectory() as directory:
    root = Path(directory).resolve()
    for name in ("broker.yaml", "policies.cedar", "providers.json"):
        (root / name).write_bytes((example / name).read_bytes())

    # --workflows requires a managed set. Seed its digest cache to avoid registry I/O.
    [provider] = json.loads((root / "providers.json").read_text())["providers"]
    source = provider["source"]
    blobs = root / "cache/store/blobs/sha256"
    blobs.mkdir(parents=True)
    (blobs / f"{digest}.wasm").write_bytes(component)
    lock = {
        "apiVersion": "dekopon.dev/provider-lock/v1alpha1",
        "providers": [{
            "providerId": "exa",
            "source": source,
            "manifestDigest": source.split("@")[1],
            "componentDigest": "sha256:" + digest,
            "componentBytes": len(component),
        }],
    }
    (root / "cache/providers.lock.yaml").write_text(json.dumps(lock))

    secret_map = json.loads((example / "secret-map.json").read_text())
    [login] = secret_map["secrets"]
    [binding] = login["bindings"]
    if (
        login["source"]["kind"] != "secureFile"
        or login["destinations"] != ["api.exa.ai"]
        or binding["capabilities"] != ["exa.search"]
        or binding["allowedPaths"] != [{"match": "exact", "path": "/search"}]
        or binding["allowedMethods"] != ["POST"]
        or binding["allowedHosts"] != ["api.exa.ai"]
        or binding["allowQuery"]
        or binding["sink"] != "httpBearer"
    ):
        sys.exit("Expected a single exa.search bearer binding for POST https://api.exa.ai/search")
    (root / "key").write_text(secrets.token_hex(16))
    login["source"]["path"] = str(root / "key")
    (root / "secret-map.json").write_text(json.dumps(secret_map))

    workflows = root / "workflows"
    workflows.mkdir()
    search = (example / "search.yaml").read_text()
    check = [
        "dekopon-brokerd", "check", "--materialized", "broker.yaml",
        "--provider-set", "providers.json", "--store", "cache", "--workflows", "workflows",
    ]
    (workflows / "exa.yaml").write_text(search)
    subprocess.run(check, cwd=root, check=True)
    print("Allowed exa search orchards (1 request)", flush=True)

    for workflow, reason in [
        (search.replace("search", "answer"), "answer: grant: unconstrained-capability"),
        (
            search.replace("search", "contents").replace("orchards", "https://example.org"),
            "contents: grant: unconstrained-capability",
        ),
        (
            search.replace("requests: 1", "requests: 2"),
            "search: budget: 2 requests against constraints.http.maxRequests 1",
        ),
    ]:
        (workflows / "exa.yaml").write_text(workflow)
        result = subprocess.run(
            check + ["--output", "json"], cwd=root, capture_output=True, text=True
        )
        expected = "would break essential workflows: exa: " + reason
        if result.returncode != 1 or expected not in result.stdout:
            sys.exit("Expected " + reason + "\n" + result.stdout + result.stderr)
        if json.loads(result.stdout)["problems"] != [expected]:
            sys.exit(result.stdout + result.stderr)
        print("Refused " + reason)

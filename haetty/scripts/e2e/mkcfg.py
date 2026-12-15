import json, sys

out, projs = sys.argv[1], sys.argv[2:]
cfg = {
    "hasCompletedOnboarding": True,
    "theme": "dark",
    "customApiKeyResponses": {"approved": ["A" * 20], "rejected": []},
    "projects": {p: {"hasTrustDialogAccepted": True, "hasCompletedProjectOnboarding": True} for p in projs},
}
with open(out, "w", encoding="utf-8") as f:
    json.dump(cfg, f, indent=1)
print(out)

# Modpack repositories

Glass Launcher can show modpacks from any public GitHub repository. Players add it in **Settings → Pack sources** as `owner/name` or by pasting its address; the packs then appear in **Discover** under **GitHub**, can be installed with one click and get updates like any other pack.

A working example: [MDevSolutions/glass-modpacks](https://github.com/MDevSolutions/glass-modpacks).

## The simple way: releases

A repository without a `modpacks.json` file is treated as **one pack**. Every GitHub release with a `.zip` or `.mrpack` file is a version of it. The name and summary come from the repository. Files with `server` in the name are left out, and pre-releases are marked as beta.

This way uses the GitHub API, which allows 60 requests an hour from one network. A repository with a list has no such limit.

## The full way: `modpacks.json`

Put this file in the root folder of the default branch:

```json
{
  "formatVersion": 1,
  "name": "My modpacks",
  "packs": [
    {
      "id": "my-pack",
      "name": "My Pack",
      "summary": "One or two sentences about the pack.",
      "author": "Me",
      "logo": "my-pack/logo.png",
      "url": "https://github.com/me/packs",
      "versions": [
        {
          "version": "1.0.0",
          "date": "2026-12-27",
          "minecraft": "1.20.1",
          "loader": "forge",
          "file": "my-pack/My-Pack-1.0.0.zip",
          "size": 4700000,
          "sha1": "974835b4910209b9d4ae1f41c66b75bf54802b50",
          "type": "release",
          "changelog": "First version."
        }
      ]
    }
  ]
}
```

| Field | Required | Notes |
| --- | --- | --- |
| `packs[].id` | yes | Do not change it later: installed instances find their updates by it. No `#`. |
| `packs[].name` | yes | |
| `versions[].version` | yes | Unique within the pack. |
| `versions[].file` | yes | A path inside the repository or an `https://` address, for example of a release file. |
| `versions[].date` | recommended | `YYYY-MM-DD` or a full ISO 8601 time. The newest version is offered as the update. |
| `versions[].sha1` | recommended | The download is checked against it. |
| `versions[].minecraft`, `loader` | recommended | Text or a list. Used by the filters in Discover. |
| `versions[].type` | no | `release` (default), `beta` or `alpha`. |
| `logo`, `url`, `author`, `summary`, `size`, `changelog` | no | `logo` is a path or an `https://` address. |

Entries with mistakes are left out, and the Console says why.

## Pack files

- **Modrinth** (`.mrpack`): works without any key.
- **CurseForge** (`.zip` with `manifest.json`): mods are downloaded from CurseForge, so the player needs a free CurseForge API key. `minecraft.recommendedRam` is used when it is higher than the player's own setting, up to 65% of the computer's memory.

GitHub refuses files over 100 MB in a repository. Attach bigger ones to a release and put their address in `file`.

Private repositories are not supported.

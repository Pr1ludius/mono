# Mono's update files (dl.monocalendar.app)

The desktop apps look for updates at `UPDATES` in `src/links.rs`
(`https://dl.monocalendar.app/mono-e93691`): a small signed manifest and the files it names.
This folder puts them there with a Cloudflare Worker that has no code, only static files. It
runs on the free plan and needs no payment method.

```text
dl/
├── wrangler.toml   the Worker "mono-dl": static files from public/, on dl.monocalendar.app
├── publish.sh      takes a release's update package and deploys it
└── public/         the files that are online (not in git; publish.sh fills it)
```

## Publish an update

After the **Release** workflow has finished for a stable version:

```bash
dl/publish.sh 0.1.0
```

It downloads `Mono-update-<version>.tar.gz` from the GitHub release (made and signed by the
workflow's *Update files* job), unpacks it into `public/mono-e93691/` and runs
`npx wrangler deploy`. Never publish a pre-release (`0.3.0-beta.1`) here: every installed Mono
reads this folder. The script refuses one.

Check what is online, against the public key in `UPDATE_KEYS`:

```bash
cargo run --release --manifest-path tools/mono-update/Cargo.toml -- verify --pubkey "<key from src/links.rs>" --url https://dl.monocalendar.app/mono-e93691
```

## Good to know

- **Nothing here is trusted by the apps.** They check the manifest's signature against
  `UPDATE_KEYS` and every file's SHA-256, so this server can only hand out what the signing
  key signed (docs/RELEASING.md, "How to ship an update").
- **Limits.** One file may be up to 25 MiB (the largest is the Mac program, about 12 MB
  compressed). Requests for static files are free and not counted on the Workers free plan.
- **Each deploy replaces the whole set**, so `public/` has to hold everything that should stay
  online. Keep the folder between releases, or just publish the newest version again: the apps
  only need the newest manifest and its files.
- **Instead of R2.** docs/RELEASING.md describes an R2 bucket for these files, and the Release
  workflow's last job (*Upload the update*) uploads there once R2 is set up. R2 has to be
  switched on in the Cloudflare dashboard first, which asks for a payment method. The address
  stays the same either way, so moving to R2 later needs no new app version: point
  `dl.monocalendar.app` at the bucket and remove this Worker.

# Install `vt` on Debian or Ubuntu

The `.deb` is for **amd64** (`dpkg --print-architecture`). On Linux ARM64, use the [release archive](../../README.md#platforms) and enable amd64 emulation.

## 1. Prepare Docker

Use your existing Docker Engine, or install the distribution package and start it:

```bash
sudo apt update
sudo apt install docker.io
sudo systemctl enable --now docker
```

Run `docker version` as your regular user. If Docker reports a socket permission error, configure Docker access before running `vt`. On a standard Docker Engine install you can add a trusted user to the `docker` group with `sudo usermod -aG docker "$USER"`, then log out and back in. Docker group membership grants root-equivalent access.

## 2. Install and check `vt`

Download `vt_0.2.0_amd64.deb` and `SHA256SUMS` from [Releases](https://github.com/monforje/vt/releases). From the download directory (adjust the filename for a different release):

```bash
sha256sum vt_0.2.0_amd64.deb
```

Check the hash against the matching entry in `SHA256SUMS`, then install the package:

```bash
sudo apt install ./vt_0.2.0_amd64.deb
vt --version
vt chrome install
vt doctor
vt shot http://localhost:3000  # Replace with the URL of your running app
```

Run `vt` as your regular user, not via `sudo`, so Chrome and run artifacts stay under your account. On Linux, `vt` uses Docker host networking, so direct `localhost` checks reach your running app.

## 3. Connect an agent (optional)

From the project root, run `vt setup --agent agents --project`. See [Agent Setup](../../README.md#agent-setup) for other install locations.

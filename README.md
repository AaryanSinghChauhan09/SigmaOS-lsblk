# SigmaOS-lsblk

lsblk(8)-compatible block device tree lister.

Enumerates `/sys/class/block` (parameterizable for tests): device
names, `maj:min`, sector counts, kind (disk/part/loop/lvm/rom),
removable/read-only flags, rotational media, model/vendor/serial,
parent topology, and mountpoints + fstype from `/proc/self/mounts`.
Renders the classic tree with `├─`/`└─` connectors and continuation
lines, matching util-linux `lsblk` output.

## Usage

```sh
lsblk [-a] [-b] [-d] [-J] [-n] [-o COLS] [-P] [-s] [-S] [-p] [-r] [-t]
```

Columns: NAME MAJ:MIN RM SIZE RO TYPE MOUNTPOINTS FSTYPE MODEL VENDOR
SERIAL TRAN. `-J` JSON, `-P` key="value" pairs, `-b` bytes, `-r` raw,
`-d` dependencies-only (top-level).

## Verification

Output diffed against util-linux `lsblk` on a live NVMe system —
identical tree, sizes (476.9G), types, and mountpoints.

## License

GPL-3.0-or-later — see LICENSE.

## What's next

- Declared next milestone: Hardware and runtime integration
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector & registry
- [SigmaOS-meta](https://github.com/AaryanSinghChauhan09/SigmaOS-meta) — fleet status & agent guide
- [SigmaOS-ISO](https://github.com/AaryanSinghChauhan09/SigmaOS-ISO) — bootable images + installers

# Protocol notes

One file per vendor protocol, e.g. `logitech-hidpp.md`, `corsair-bragi.md`,
`turtle-beach.md`. Drivers must only use facts that are written down here,
with a source. Other projects give us **knowledge, not code**: the notes are
written in our own words, and code or long text from other projects is
never pasted here (see "Licensing and other projects" in
CONTRIBUTING.md).

## Template

Copy this into a new file and fill it in.

```markdown
# <Vendor> <protocol name>

Short summary: which devices use it, how mature our knowledge is.

## Device IDs

| Device | Connection | Vendor ID | Product ID | Interface / usage page |
| ------ | ---------- | --------- | ---------- | ---------------------- |

## Report format

Byte layout of requests and responses, as a table or diagram:

| Offset | Size | Meaning |
| ------ | ---- | ------- |

Report IDs, lengths, endianness, how errors are signalled.

## Commands

One subsection per command:

### <Command name>

- Request: `xx xx xx ...` with field meanings
- Response: `xx xx ...`
- Notes: value ranges, quirks, differences between devices
- Source: [S1]

## Open questions

Things observed but not understood. Never send these to a device.

## Sources

Knowledge, not code: we cite where a fact comes from; we never copy code
from it. Prefer facts confirmed by our own capture.

- [S1] project / document / capture, with a link or the capture file name and
  date, firmware version of the device
- For a fact taken from another project: also say whether we confirmed it
  with our own capture (`confirmed: <capture file>` / `not yet confirmed`)
```

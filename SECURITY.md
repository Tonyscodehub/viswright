# Security

## Reporting a problem

Please report security issues privately through GitHub's **Report a vulnerability** button on the repository's Security tab rather than in a public issue.

## How Viswright treats files

Drawings, stencils, CSV files and pictures are treated as untrusted:

- Visio packages are size-limited (256 MB file, 64 MB per part, 512 MB decompressed in total, 20,000 parts) so zip bombs are refused rather than inflated.
- XML nesting is capped at 256 levels and group nesting at 16, with loop detection for masters that refer to themselves, so crafted files cannot crash the app through recursion.
- Every number read from a file is checked to be finite and clamped to a sane range.
- Pictures are decoded with limits (20,000 px per side, 256 MB of memory) and shown at most 4,096 px per side.
- Hyperlinks in drawings only open if they are web (http/https) or email links, and only after you confirm the address. File paths, network shares and other protocol handlers are never opened.
- No network access, no macros, and no code in a drawing is ever run. Visio ShapeSheet formulas are not evaluated.
- Exported CSV reports neutralise cells that would otherwise be run as spreadsheet formulas.

## Verifying downloads

Each release includes `SHA256SUMS.txt`. Check a download with `sha256sum -c SHA256SUMS.txt --ignore-missing` on Linux or macOS, or `Get-FileHash <file>` in PowerShell.

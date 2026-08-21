# One-off generator: extracts name bases + vowels from the JavaScript
# sources into Rust const tables. Run from repo root:
#   pwsh -File tools/generate_name_bases.ps1
$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$namesPath = Join-Path $repoRoot "modules\names-generator.js"
$langPath = Join-Path $repoRoot "utils\languageUtils.js"
$outDir = Join-Path $repoRoot "crates\fmg-core\src\modules\names"
$outPath = Join-Path $outDir "name_bases.rs"

New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$utf8 = New-Object System.Text.UTF8Encoding($false)
$namesJs = [System.IO.File]::ReadAllText($namesPath, $utf8)
$langJs = [System.IO.File]::ReadAllText($langPath, $utf8)

function ConvertTo-RustString([string]$jsString) {
    # JS string bodies here contain no backslash escapes except none we
    # have observed; still escape defensively for Rust literals.
    $escaped = $jsString.Replace('\', '\\').Replace('"', '\"')
    return '"' + $escaped + '"'
}

# Extract the VOWELS template literal.
$vowelMatch = [regex]::Match($langJs, 'const VOWELS = `([^`]*)`;')
if (-not $vowelMatch.Success) { throw "VOWELS not found in languageUtils.js" }
$vowelsRust = ConvertTo-RustString $vowelMatch.Groups[1].Value

# Extract every name-base entry object.
$entryRegex = [regex]'\{\s*name:\s*"((?:[^"\\]|\\.)*)",\s*i:\s*(\d+),\s*min:\s*(\d+),\s*max:\s*(\d+),\s*d:\s*"((?:[^"\\]|\\.)*)",\s*m:\s*([0-9.]+),\s*b:\s*"((?:[^"\\]|\\.)*)"\s*\}'
$entries = $entryRegex.Matches($namesJs)
if ($entries.Count -lt 40) { throw ("Expected 40+ name bases, found " + $entries.Count) }

$sb = New-Object System.Text.StringBuilder
[void]$sb.AppendLine("//! Embedded name-base data transcribed verbatim from")
[void]$sb.AppendLine("//! modules/names-generator.js getNameBases() and the vowel set from")
[void]$sb.AppendLine("//! utils/languageUtils.js. Regenerate via tools/generate_name_bases.ps1.")
[void]$sb.AppendLine()
[void]$sb.AppendLine("/// Characters treated as vowels during suffix blending.")
[void]$sb.AppendLine(("pub const VOWELS: &str = " + $vowelsRust + ";"))
[void]$sb.AppendLine()
[void]$sb.AppendLine("/// One culture's naming corpus plus generation constraints.")
[void]$sb.AppendLine("#[derive(Debug, Clone)]")
[void]$sb.AppendLine("pub struct NameBase {")
[void]$sb.AppendLine("    /// Stable numeric identifier (JS field `i`).")
[void]$sb.AppendLine("    pub index: u8,")
[void]$sb.AppendLine("    /// Display name, e.g. German.")
[void]$sb.AppendLine("    pub name: &'static str,")
[void]$sb.AppendLine("    /// Shortest acceptable generated name.")
[void]$sb.AppendLine("    pub min_length: u8,")
[void]$sb.AppendLine("    /// Longest acceptable generated name.")
[void]$sb.AppendLine("    pub max_length: u8,")
[void]$sb.AppendLine("    /// Letters allowed to double up inside one name.")
[void]$sb.AppendLine("    pub duplicate_exceptions: &'static str,")
[void]$sb.AppendLine("    /// Historical multi-word rate (unused by generation).")
[void]$sb.AppendLine("    pub multiword_rate: f64,")
[void]$sb.AppendLine("    /// Comma-separated example names feeding the Markov chain.")
[void]$sb.AppendLine("    pub corpus: &'static str,")
[void]$sb.AppendLine("}")
[void]$sb.AppendLine()
[void]$sb.AppendLine("/// All 43 shipped bases, ordered by [`NameBase::index`].")
[void]$sb.AppendLine("pub const NAME_BASES: &[NameBase] = &[")

foreach ($entry in $entries) {
    $name = ConvertTo-RustString $entry.Groups[1].Value
    $index = $entry.Groups[2].Value
    $min = $entry.Groups[3].Value
    $max = $entry.Groups[4].Value
    $dupl = ConvertTo-RustString $entry.Groups[5].Value
    $multiword = $entry.Groups[6].Value
    if (-not $multiword.Contains('.')) { $multiword = $multiword + '.0' }
    if ($multiword.StartsWith('.')) { $multiword = '0' + $multiword }
    $corpus = ConvertTo-RustString $entry.Groups[7].Value

    [void]$sb.AppendLine("    NameBase {")
    [void]$sb.AppendLine("        index: $index,")
    [void]$sb.AppendLine("        name: $name,")
    [void]$sb.AppendLine("        min_length: $min,")
    [void]$sb.AppendLine("        max_length: $max,")
    [void]$sb.AppendLine("        duplicate_exceptions: $dupl,")
    [void]$sb.AppendLine("        multiword_rate: $multiword,")
    [void]$sb.AppendLine("        corpus: $corpus,")
    [void]$sb.AppendLine("    },")
}

[void]$sb.AppendLine("];")

[System.IO.File]::WriteAllText($outPath, $sb.ToString(), $utf8)
Write-Host ("Wrote " + $entries.Count + " name bases to " + $outPath)

# Extracts COA data tables verbatim from modules/coa-generator.js into
# crates/fmg-core/src/modules/coa/tables.rs.
#
# Table shapes handled:
#   - flat weighted maps   {key: n, ...}          -> &[(&str, u32)]
#   - two-level maps       {group: {...}}         -> &[(&str, &[(&str, u32)])]
#   - three-level          ordinaries.data        -> &[(&str, &[(&str, &[(&str, u32)])])]
#   - chargeData metadata  {name: {colors, natural, positions{}, sinister, reversed}}
#
# `+P(x)` runtime weights are emitted as 1; generate() applies the roll.
param(
    [string]$Source = "modules/coa-generator.js",
    [string]$Output = "crates/fmg-core/src/modules/coa/tables.rs"
)

$ErrorActionPreference = "Stop"
$js = [System.IO.File]::ReadAllText($Source)
$sb = [System.Text.StringBuilder]::new()
$script:CurrentTable = "?"

function Get-TableBody([string]$text, [string]$name) {
    $marker = "const $name = {"
    $start = $text.IndexOf($marker)
    if ($start -lt 0) { throw "table '$name' not found" }
    $i = $start + $marker.Length
    $depth = 1
    while ($depth -gt 0) {
        $c = $text[$i]
        if ($c -eq '{') { $depth++ } elseif ($c -eq '}') { $depth-- }
        $i++
    }
    return $text.Substring($start + $marker.Length, $i - $start - $marker.Length - 1)
}

function Split-TopLevel([string]$body) {
    $result = New-Object System.Collections.Generic.List[string]
    $buf = New-Object System.Text.StringBuilder
    $depth = 0
    foreach ($ch in $body.ToCharArray()) {
        if ($ch -eq '{') { $depth++ }
        elseif ($ch -eq '}') { $depth-- }
        if ($ch -eq ',' -and $depth -eq 0) {
            if ($buf.Length -gt 0) { $result.Add($buf.ToString()); [void]$buf.Clear() }
        } else {
            [void]$buf.Append($ch)
        }
    }
    if ($buf.Length -gt 0) { $result.Add($buf.ToString()) }
    return $result
}

function Convert-Entries([string]$body) {
    $body = $body.Trim()
    if ($body.StartsWith('{')) { $body = $body.Trim('{', '}', ' ', "`r", "`n", ',') }
    $result = New-Object System.Collections.Generic.List[object]
    foreach ($part in (Split-TopLevel $body)) {
        $trimmed = $part.Trim()
        $idx = $trimmed.IndexOf('//')
        if ($idx -ge 0) { $trimmed = $trimmed.Substring(0, $idx).Trim() }
        if ($trimmed.Length -eq 0) { continue }
        $colon = $trimmed.IndexOf(':')
        if ($colon -lt 0) { continue }
        $obj = New-Object psobject -Property @{
            key   = $trimmed.Substring(0, $colon).Trim().Trim('"')
            value = $trimmed.Substring($colon + 1).Trim()
        }
        $result.Add($obj)
    }
    return $result
}

function Weight2([string]$raw, [string]$where) {
    $t = $raw.Trim()
    if ($t -match '\+P\(') { return 1 }
    if ($t -match '^-?\d+$') { return [int]$t }
    throw "unhandled weight in $where : '$t'"
}

function Pairs-Flat([string]$body, [string]$where) {
    $pairs = @()
    foreach ($e in (Convert-Entries $body)) {
        if ($e.value -match '\{') { throw "unexpected nested in $where/$($e.key)" }
        $pairs += ('("{0}", {1})' -f $e.key, (Weight2 $e.value "$where/$($e.key)"))
    }
    return $pairs
}

function Emit-Flat([string]$rustName, [string]$jsName, [string]$doc) {
    Write-Host "Emit-Flat $jsName"
    $pairs = Pairs-Flat (Get-TableBody $js $jsName) $jsName
    $lines = @(); foreach ($p in $pairs) { $lines += ('    {0},' -f $p) }
    return "// $doc`npub const ${rustName}: &[(&str, u32)] = &[`n" + ($lines -join "`n") + "`n];`n"
}

function Emit-FlatSub([string]$rustName, [string]$parent, [string]$key, [string]$doc) {
    Write-Host "Emit-FlatSub $parent/$key"
    $pairs = Pairs-Flat (Get-SubTable $parent $key) "$parent/$key"
    $lines = @(); foreach ($p in $pairs) { $lines += ('    {0},' -f $p) }
    return "// $doc`npub const ${rustName}: &[(&str, u32)] = &[`n" + ($lines -join "`n") + "`n];`n"
}

function Emit-Nested([string]$rustName, [string]$jsName, [string]$doc) {
    Write-Host "Emit-Nested $jsName"
    $groups = @()
    foreach ($part in (Split-TopLevel (Get-TableBody $js $jsName))) {
        $t = $part.Trim(); if ($t.Length -eq 0) { continue }
        $c = $t.IndexOf(':')
        $g = $t.Substring(0, $c).Trim().Trim('"')
        $innerRaw = $t.Substring($c + 1).Trim()
        if (-not $innerRaw.StartsWith('{')) { throw "expected nested group in $jsName/$g" }
        $inner = Pairs-Flat $innerRaw "$jsName/$g"
        $groups += ('    ("{0}", &[{1}]),' -f $g, ($inner -join ", "))
    }
    return "// $doc`npub const ${rustName}: &[(&str, &[(&str, u32)])] = &[`n" + ($groups -join "`n") + "`n];`n"
}

function Emit-NestedSub([string]$rustName, [string]$parent, [string]$key, [string]$doc) {
    Write-Host "Emit-NestedSub $parent/$key"
    $groups = @()
    foreach ($part in (Split-TopLevel (Get-SubTable $parent $key))) {
        $t = $part.Trim(); if ($t.Length -eq 0) { continue }
        $c = $t.IndexOf(':')
        $g = $t.Substring(0, $c).Trim().Trim('"')
        $innerRaw = $t.Substring($c + 1).Trim()
        if (-not $innerRaw.StartsWith('{')) { throw "expected nested group in $parent/$key/$g" }
        $inner = @()
        foreach ($e in (Convert-Entries $innerRaw)) {
            if ($e.value -match '^\{') {
                # third level (e.g. ordinaries.data.bar.positionsOn)
                $lvl3 = @()
                foreach ($e3 in (Convert-Entries $e.value)) {
                    $lvl3 += ('("{0}", {1})' -f $e3.key, (Weight2 $e3.value "$parent/$key/$g/$($e.key)"))
                }
                $inner += ('("{0}", &[{1}])' -f $e.key, ($lvl3 -join ", "))
            } else {
                $inner += ('("{0}", {1})' -f $e.key, (Weight2 $e.value "$parent/$key/$g"))
            }
        }
        $groups += ('    ("{0}", &[{1}]),' -f $g, ($inner -join ", "))
    }
    # ordinaries.data needs a third level even when absent elsewhere; emit
    # the 3-level signature unconditionally for this table name.
    $sig = if ($rustName -eq "ORDINARIES_DATA") { "&[(&str, &[(&str, &[(&str, u32)])])]" } else { "&[(&str, &[(&str, u32)])]" }
    return "// $doc`npub const ${rustName}: $sig = &[`n" + ($groups -join "`n") + "`n];`n"
}

function Emit-NestedSub3([string]$rustName, [string]$parent, [string]$key, [string]$doc) {
    Write-Host "Emit-NestedSub3 $parent/$key"
    $groups = @()
    foreach ($part in (Split-TopLevel (Get-SubTable $parent $key))) {
        $t = $part.Trim(); if ($t.Length -eq 0) { continue }
        $c = $t.IndexOf(':')
        $g = $t.Substring(0, $c).Trim().Trim('"')
        $mid = @()
        foreach ($e in (Convert-Entries $t.Substring($c + 1).Trim())) {
            $lvl3 = @()
            foreach ($e3 in (Convert-Entries $e.value)) {
                $lvl3 += ('("{0}", {1})' -f $e3.key, (Weight2 $e3.value "$parent/$key/$g"))
            }
            $mid += ('("{0}", &[{1}])' -f $e.key, ($lvl3 -join ", "))
        }
        $groups += ('    ("{0}", &[{1}]),' -f $g, ($mid -join ", "))
    }
    return "// $doc`npub const ${rustName}: &[(&str, &[(&str, &[(&str, u32)])])] = &[`n" + ($groups -join "`n") + "`n];`n"
}

function Emit-GroupsFromMixed([string]$rustName, [string]$jsName, [string[]]$skip, [string]$doc) {
    Write-Host "Emit-GroupsFromMixed $jsName"
    $groups = @()
    foreach ($part in (Split-TopLevel (Get-TableBody $js $jsName))) {
        $t = $part.Trim()
        $idx = $t.IndexOf('//'); if ($idx -ge 0) { $t = $t.Substring(0, $idx).Trim() }
        if ($t.Length -eq 0) { continue }
        $c = $t.IndexOf(':')
        $g = $t.Substring(0, $c).Trim().Trim('"')
        if ($skip -contains $g) { continue }
        $innerRaw = $t.Substring($c + 1).Trim()
        if (-not $innerRaw.StartsWith('{')) { continue }
        $inner = Pairs-Flat $innerRaw "$jsName/$g"
        $groups += ('    ("{0}", &[{1}]),' -f $g, ($inner -join ", "))
    }
    return "// $doc`npub const ${rustName}: &[(&str, &[(&str, u32)])] = &[`n" + ($groups -join "`n") + "`n];`n"
}

function Get-SubTable([string]$parentJsName, [string]$key) {
    $parent = Get-TableBody $js $parentJsName
    # locate the key as a whole word followed by ':'
    $m = [regex]::Match($parent, '(?m)^\s*(?:"' + $key + '"|' + $key + ')\s*:\s*')
    if (-not $m.Success) { throw "subtable '$key' not found in $parentJsName" }
    $i = $m.Index + $m.Length
    while ($i -lt $parent.Length -and [char]::IsWhiteSpace($parent[$i])) { $i++ }
    if ($parent[$i] -eq '{') {
        # brace-match the nested object
        $depth = 1; $j = $i + 1
        while ($depth -gt 0) {
            $ch = $parent[$j]
            if ($ch -eq '{') { $depth++ } elseif ($ch -eq '}') { $depth-- }
            $j++
        }
        return $parent.Substring($i + 1, $j - $i - 2)
    }
    # scalar: up to end of line
    $nl = $parent.IndexOf("`n", $i)
    if ($nl -lt 0) { $nl = $parent.Length }
    return $parent.Substring($i, $nl - $i).Trim().TrimEnd(',')
}

# ---------------------------------------------------------------- emissions
function Emit-ChargesPart([string]$key, [string]$rustName, [string]$doc) {
    $pairs = Pairs-Flat $sub "charges/$key"
    return "// $doc`npub const ${rustName}: &[(&str, u32)] = &[`n" + ($pairs -join "`n") + "`n];`n"
}

$r12 = Emit-GroupsFromMixed "CHARGE_GROUPS" "charges" @("types", "single", "semy") "Weighted specific charges per group (JS charges.<group>)."

$r1 = Emit-Flat "LINES" "lines" "Division/ordinary line patterns (JS lines)."
[void]$sb.Append($r1)
$r2 = Emit-FlatSub "ORDINARIES_LINED" "ordinaries" "lined" "Ordinaries drawn with line patterns."
[void]$sb.Append($r2)
$r3 = Emit-FlatSub "ORDINARIES_STRAIGHT" "ordinaries" "straight" "Ordinaries without line decoration."
[void]$sb.Append($r3)
$r3b = Emit-FlatSub "DIVISION_VARIANTS" "divisions" "variants" "Division variant pool (JS divisions.variants)."
[void]$sb.Append($r3b)
$r4 = Emit-Nested "TINCTURES" "tinctures" "Tincture category weights per element (JS tinctures)."
[void]$sb.Append($r4)
$r5 = Emit-Nested "TYPE_MAPPING" "typeMapping" "Burg-type to weighted charge pools (JS typeMapping)."
[void]$sb.Append($r5)
$r6 = Emit-NestedSub3 "ORDINARIES_DATA" "ordinaries" "data" "Ordinary placement metadata (JS ordinaries.data)."
[void]$sb.Append($r6)
$r7 = Emit-NestedSub "POSITIONS_DIVISIONS" "positions" "divisions" "Charge positions inside divisions (JS positions.divisions)."
[void]$sb.Append($r7)
$r7b = Emit-FlatSub "POSITIONS_CONVENTIONAL" "positions" "conventional" "Conventional charge positions."
[void]$sb.Append($r7b)
$r7c = Emit-FlatSub "POSITIONS_COMPLEX" "positions" "complex" "Complex charge positions."
[void]$sb.Append($r7c)
$r7d = Emit-GroupsFromMixed "DIVISION_LINES" "divisions" @("variants") "Per-division line pattern sets (JS divisions.<per*>)."
[void]$sb.Append($r7d)
$r8 = Emit-Nested "SHIELDS" "shields" "Shield shape pools (JS shields)."
[void]$sb.Append($r8)
$r9 = Emit-ChargesPart "types" "CHARGES_TYPES" "Charge group selection pool (JS charges.types)."
[void]$sb.Append($r9)
$r10 = Emit-ChargesPart "single" "CHARGES_SINGLE" "Single-charge group pool (JS charges.single)."
[void]$sb.Append($r10)
$r11 = Emit-ChargesPart "semy" "CHARGES_SEMY" "Semy group pool (JS charges.semy)."
[void]$sb.Append($r11)
$r12 = Emit-GroupsFromMixed "CHARGE_GROUPS" "charges" @("types", "single", "semy") "Weighted specific charges per group (JS charges.<group>)."
[void]$sb.Append($r12)

$cdBody = Get-TableBody $js "chargeData"
$rows = @()
foreach ($part in (Split-TopLevel $cdBody)) {
    $t = $part.Trim(); if ($t.Length -eq 0) { continue }
    $c = $t.IndexOf(':')
    $name = $t.Substring(0, $c).Trim().Trim('"')
    $meta = $t.Substring($c + 1).Trim()
    $colors = 1; $natural = ""; $positions = ""; $sinister = $false; $reversed = $false
    foreach ($e in (Convert-Entries $meta)) {
        switch ($e.key) {
            'colors' { $colors = [int]$e.value }
            'natural' { $natural = $e.value.Trim("'", '"') }
            'positions' { $positions = ($e.value -replace '\s', '') }
            'sinister' { $sinister = ($e.value -eq 'true') }
            'reversed' { $reversed = ($e.value -eq 'true') }
        }
    }
    $posOut = "None"
    if ($positions.Length -gt 0) {
        $pp = @()
        foreach ($e in (Convert-Entries $positions)) {
            $pp += ('("{0}", {1})' -f $e.key, (Weight2 $e.value "chargeData/$name"))
        }
        $posOut = "Some(&[" + ($pp -join ", ") + "])"
    }
    $natOut = if ($natural.Length -gt 0) { 'Some("' + $natural + '")' } else { "None" }
    $sOut = "$sinister".ToLower(); $rOut = "$reversed".ToLower()
    $rows += ('    ChargeData {{ name: "{0}", colors: {1}, natural: {2}, positions: {3}, sinister: {4}, reversed: {5} }},' -f $name, $colors, $natOut, $posOut, $sOut, $rOut)
}

[void]$sb.AppendLine("/// Per-charge metadata (JS chargeData).")
[void]$sb.AppendLine("pub struct ChargeData {")
[void]$sb.AppendLine("    pub name: &'static str,")
[void]$sb.AppendLine("    pub colors: u8,")
[void]$sb.AppendLine("    pub natural: Option<&'static str>,")
[void]$sb.AppendLine("    pub positions: Option<&'static [(&'static str, u32)]>,")
[void]$sb.AppendLine("    pub sinister: bool,")
[void]$sb.AppendLine("    pub reversed: bool,")
[void]$sb.AppendLine("}")
[void]$sb.AppendLine("pub const CHARGE_DATA: &[ChargeData] = &[" + ($rows -join "`n") + "];")

[System.IO.File]::WriteAllText($Output, $sb.ToString())
Write-Host "wrote $Output with $($rows.Count) charge rows"
# Extracts COA data tables verbatim from modules/coa-generator.js into
# crates/fmg-core/src/modules/coa/tables.rs.
#
# Handles the table shapes used by coa-generator.js:
#   - flat weighted maps   {key: n, ...}          -> &[(&str, u32)]
#   - two-level maps       {group: {...}}         -> &[(&str, &[(&str, u32)])]
#   - chargeData metadata  {name: {colors, natural, positions{}, sinister, reversed}}
#
# `+P(x)` runtime weights are emitted as 1 (the JS roll gates a rare
# category; behavior is preserved at generate() time).
param(
    [string]$Source = "modules/coa-generator.js",
    [string]$Output = "crates/fmg-core/src/modules/coa/tables.rs"
)

$ErrorActionPreference = "Stop"
$js = [System.IO.File]::ReadAllText($Source)
$sb = [System.Text.StringBuilder]::new()

function Get-TableBody([string]$text, [string]$name) {
    $marker = "const $name = {"
    $start = $text.IndexOf($marker)
    if ($start -lt 0) { throw "table '$name' not found" }
    $i = $start + $marker.Length
    $depth = 1
    while ($depth -gt 0) {
        $c = $text[$i]
        if ($c -eq '{') { $depth++ }
        elseif ($c -eq '}') { $depth-- }
        $i++
    }
    return $text.Substring($start + $marker.Length, $i - $start - $marker.Length - 1)
}

function Split-TopLevel([string]$body) {
    $result = New-Object System.Collections.Generic.List[string]
    $sb = New-Object System.Text.StringBuilder
    $depth = 0
    foreach ($ch in $body.ToCharArray()) {
        if ($ch -eq '{') { $depth++ }
        elseif ($ch -eq '}') { $depth-- }
        if ($ch -eq ',' -and $depth -eq 0) {
            if ($sb.Length -gt 0) { $result.Add($sb.ToString()); [void]$sb.Clear() }
        } else {
            [void]$sb.Append($ch)
        }
    }
    if ($sb.Length -gt 0) { $result.Add($sb.ToString()) }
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
        $key = $trimmed.Substring(0, $colon).Trim().Trim('"')
        $value = $trimmed.Substring($colon + 1).Trim()
        $obj = New-Object psobject -Property @{ key = $key; value = $value }
        $result.Add($obj)
    }
    return $result
}
function Weight([string]$raw) {
    if ($raw -match '\+P\(') { return 1 }
    if ($raw -match '^-?\d+$') { return [int]$raw }
    throw "unhandled weight: '$raw'"
}
$script:CurrentTable = "?"

function Weight2([string]$raw, [string]$table, [string]$key) {
    $t = $raw.Trim()
    if ($t -match '\+P\(') { return 1 }
    if ($t -match '^-?\d+$') { return [int]$t }
    throw "unhandled weight in $table/$key : '$t'"
}

function Emit-Flat([string]$rustName, [string]$jsName, [string]$doc) {
    Write-Host "Emit-Flat $jsName"
    $script:CurrentTable = $jsName
    $body = Get-TableBody $js $jsName
    $entries = Convert-Entries $body
    $pairs = @()
    foreach ($e in $entries) {
        if ($e.value -match '\{') { throw "unexpected nested entry in $jsName/$($e.key)" }
        $w = Weight2 $e.value $jsName $e.key
        $pairs += ('    ("{0}", {1}),' -f $e.key, $w)
    }
    return "// $doc`npub const ${rustName}: &[(&str, u32)] = &[`n" + ($pairs -join "`n") + "`n];`n"
}

function Emit-Nested([string]$rustName, [string]$jsName, [string]$doc) {
    Write-Host "Emit-Nested $jsName"
    $script:CurrentTable = $jsName
    $body = Get-TableBody $js $jsName
    $groups = @()
    foreach ($part in (Split-TopLevel $body)) {
        $trimmed = $part.Trim()
        if ($trimmed.Length -eq 0) { continue }
        $colon = $trimmed.IndexOf(':')
        $gkey = $trimmed.Substring(0, $colon).Trim().Trim('"')
        $innerRaw = $trimmed.Substring($colon + 1).Trim()
        if (-not $innerRaw.StartsWith('{')) { throw "expected nested group in $jsName/$gkey" }
        $inner = @()
        foreach ($e in (Convert-Entries $innerRaw)) {
            $inner += ('("{0}", {1})' -f $e.key, (Weight2 $e.value $jsName $gkey))
        }
        $groups += ('    ("{0}", &[{1}]),' -f $gkey, ($inner -join ", "))
    }
    return "// $doc`npub const ${rustName}: &[(&str, &[(&str, u32)])] = &[`n" + ($groups -join "`n") + "`n];`n"
}

function Emit-FlatSub([string]$rustName, [string]$parent, [string]$key, [string]$doc) {
    Write-Host "Emit-FlatSub $parent/$key"
    $script:CurrentTable = "$parent/$key"
    $entries = Convert-Entries (Get-SubTable $parent $key)
    $pairs = @()
    foreach ($e in $entries) {
        if ($e.value -match '\{') { throw "unexpected nested in $parent/$key/$($e.key)" }
        $w = Weight2 $e.value $parent "$key/$($e.key)"
        $pairs += ('    ("{0}", {1}),' -f $e.key, $w)
    }
    return "// $doc`npub const ${rustName}: &[(&str, u32)] = &[`n" + ($pairs -join "`n") + "`n];`n"
}

function Emit-NestedSub([string]$rustName, [string]$parent, [string]$key, [string]$doc) {
    Write-Host "Emit-NestedSub $parent/$key"
    $script:CurrentTable = "$parent/$key"
    $body = Get-SubTable $parent $key
    $groups = @()
    foreach ($part in (Split-TopLevel $body)) {
        $trimmed = $part.Trim()
        if ($trimmed.Length -eq 0) { continue }
        $colon = $trimmed.IndexOf(':')
        $gkey = $trimmed.Substring(0, $colon).Trim().Trim('"')
        $innerRaw = $trimmed.Substring($colon + 1).Trim()
        if (-not $innerRaw.StartsWith('{')) { throw "expected nested group $gkey" }
        $inner = @()
        foreach ($e in (Convert-Entries $innerRaw)) {
            if ($e.value -match '^\{') {
                # third level: e.g. data.bar.positionsOn = {pos: weight}
                $lvl3 = @()
                foreach ($e3 in (Convert-Entries $e.value)) {
                    $lvl3 += ('("{0}", {1})' -f $e3.key, (Weight2 $e3.value $parent "$key/$gkey/$($e.key)"))
                }
                $inner += ('("{0}", &[{1}])' -f $e.key, ($lvl3 -join ", "))
            } else {
                $inner += ('("{0}", {1})' -f $e.key, (Weight2 $e.value $parent "$key/$gkey"))
            }
        }
        $groups += ('    ("{0}", &[{1}]),' -f $gkey, ($inner -join ", "))
    }
    return "// $doc`npub const ${rustName}: &[(&str, &[(&str, u32)])] = &[`n" + ($groups -join "`n") + "`n];`n"
}

function Emit-NestedSub3([string]$rustName, [string]$parent, [string]$key, [string]$doc) {

}
    throw "subtable '$key' not found in $parentJsName"
    }
        return $trimmed.Substring($colon + 1).Trim().Trim('{', '}', ',', ' ')
        if ($trimmed.Substring(0, $colon).Trim().Trim('"') -ne $key) { continue }
        $colon = $trimmed.IndexOf(':')
        if (-not $trimmed.StartsWith("`"$key`"") -and -not $trimmed.StartsWith("$key" + ':') -and -not $trimmed.StartsWith("$key ")) { continue }
        $trimmed = $part.Trim()
    foreach ($part in (Split-TopLevel $parent)) {
    $parent = Get-TableBody $js $parentJsName
function Get-SubTable([string]$parentJsName, [string]$key) {
}
    return "// $doc`npub const ${rustName}: &[(&str, &[(&str, u32)])] = &[`n" + ($groups -join "`n") + "`n];`n"
    }
        $groups += ('    ("{0}", &[{1}]),' -f $gkey, ($inner -join ", "))
        }
            $inner += ('("{0}", {1})' -f $e.key, (Weight2 $e.value $jsName $gkey))
        foreach ($e in (Convert-Entries $innerRaw)) {
        $inner = @()
        if (-not $innerRaw.StartsWith('{')) { continue }
        $innerRaw = $trimmed.Substring($colon + 1).Trim()
        if ($skip -contains $gkey) { continue }
        $gkey = $trimmed.Substring(0, $colon).Trim().Trim('"')
        $colon = $trimmed.IndexOf(':')
        if ($trimmed.Length -eq 0) { continue }
        if ($idx -ge 0) { $trimmed = $trimmed.Substring(0, $idx).Trim() }
        $idx = $trimmed.IndexOf('//')
        $trimmed = $part.Trim()
    foreach ($part in (Split-TopLevel $body)) {
    $groups = @()
    $body = Get-TableBody $js $jsName
    $script:CurrentTable = $jsName
    Write-Host "Emit-GroupsFromMixed $jsName"
function Emit-GroupsFromMixed([string]$rustName, [string]$jsName, [string[]]$skip, [string]$doc) {
}
function Emit-GroupsFromMixed([string]$rustName, [string]$jsName, [string[]]$skip, [string]$doc) {
    Write-Host "Emit-GroupsFromMixed $jsName"
    $script:CurrentTable = $jsName
    $body = Get-TableBody $js $jsName
    $groups = @()
    foreach ($part in (Split-TopLevel $body)) {
        $trimmed = $part.Trim()
        $idx = $trimmed.IndexOf('//')
        if ($idx -ge 0) { $trimmed = $trimmed.Substring(0, $idx).Trim() }
        if ($trimmed.Length -eq 0) { continue }
        $colon = $trimmed.IndexOf(':')
        $gkey = $trimmed.Substring(0, $colon).Trim().Trim('"')
        if ($skip -contains $gkey) { continue }
        $innerRaw = $trimmed.Substring($colon + 1).Trim()
        if (-not $innerRaw.StartsWith('{')) { continue }
        $inner = @()
        foreach ($e in (Convert-Entries $innerRaw)) {
            $inner += ('("{0}", {1})' -f $e.key, (Weight2 $e.value $jsName $gkey))
        }
        $groups += ('    ("{0}", &[{1}]),' -f $gkey, ($inner -join ", "))
    }
    return "// $doc`npub const ${rustName}: &[(&str, &[(&str, u32)])] = &[`n" + ($groups -join "`n") + "`n];`n"
}
function Get-SubTable([string]$parentJsName, [string]$key) {
    $parent = Get-TableBody $js $parentJsName
    foreach ($part in (Split-TopLevel $parent)) {
        $trimmed = $part.Trim()
        if (-not $trimmed.StartsWith("`"$key`"") -and -not $trimmed.StartsWith("$key" + ':') -and -not $trimmed.StartsWith("$key ")) { continue }
        $colon = $trimmed.IndexOf(':')
        if ($trimmed.Substring(0, $colon).Trim().Trim('"') -ne $key) { continue }
        return $trimmed.Substring($colon + 1).Trim().Trim('{', '}', ',', ' ')
    }
    throw "subtable '$key' not found in $parentJsName"
}

function Emit-NestedSub3([string]$rustName, [string]$parent, [string]$key, [string]$doc) {
    Write-Host "Emit-NestedSub3 $parent/$key"
    $body = Get-SubTable $parent $key
    $groups = @()
    foreach ($part in (Split-TopLevel $body)) {
        $trimmed = $part.Trim()
        if ($trimmed.Length -eq 0) { continue }
        $colon = $trimmed.IndexOf(':')
        $gkey = $trimmed.Substring(0, $colon).Trim().Trim('"')
        $innerRaw = $trimmed.Substring($colon + 1).Trim()
        $mid = @()
        foreach ($e in (Convert-Entries $innerRaw)) {
            $lvl3 = @()
            foreach ($e3 in (Convert-Entries $e.value)) {
                $lvl3 += ('("{0}", {1})' -f $e3.key, (Weight2 $e3.value $parent "$key/$gkey"))
            }
            $mid += ('("{0}", &[{1}])' -f $e.key, ($lvl3 -join ", "))
        }
        $groups += ('    ("{0}", &[{1}]),' -f $gkey, ($mid -join ", "))
    }
    return "// $doc`npub const ${rustName}: &[(&str, &[(&str, &[(&str, u32)])])] = &[`n" + ($groups -join "`n") + "`n];`n"
}
function Emit-GroupsFromMixed([string]$rustName, [string]$jsName, [string[]]$skip, [string]$doc) {
    # Emit only brace-valued entries (weighted groups), skipping named keys.
    $body = Get-TableBody $js $jsName
    $groups = @()
    foreach ($part in (Split-TopLevel $body)) {
        $trimmed = $part.Trim()
        $idx = $trimmed.IndexOf('//')
        if ($idx -ge 0) { $trimmed = $trimmed.Substring(0, $idx).Trim() }
        if ($trimmed.Length -eq 0) { continue }
        $colon = $trimmed.IndexOf(':')
        $key = $trimmed.Substring(0, $colon).Trim().Trim('"')
        if ($skip -contains $key) { continue }
        $innerRaw = $trimmed.Substring($colon + 1).Trim()
        if (-not $innerRaw.StartsWith('{')) { continue }
        $inner = (Convert-Entries $innerRaw | ForEach-Object {
            ('("{0}", {1})' -f $_.key, (Weight $_.value))
        }) -join ", "
        $groups += ('    ("{0}", &[{1}]),' -f $key, $inner)
    }
    return "// $doc`npub const ${rustName}: &[(&str, &[(&str, u32)])] = &[`n$($groups -join "`n")`n];`n"
}

# --- simple weighted maps -------------------------------------------------
$r1 = Emit-Flat "LINES" "lines" "Division/ordinary line patterns (JS lines)."
Write-Host ("LINES r1 null=" + ($null -eq $r1))
[void]$sb.Append($r1)
$r2 = Emit-FlatSub "ORDINARIES_LINED" "ordinaries" "lined" "Ordinaries drawn with line patterns."
[void]$sb.Append($r2)
$r3 = Emit-FlatSub "ORDINARIES_STRAIGHT" "ordinaries" "straight" "Ordinaries without line decoration."
[void]$sb.Append($r3)

# --- nested tables --------------------------------------------------------
$r4 = Emit-Nested "TINCTURES" "tinctures" "Tincture category weights per element (JS tinctures)."
[void]$sb.Append($r4)
$r5 = Emit-Nested "TYPE_MAPPING" "typeMapping" "Burg-type to weighted charge pools (JS typeMapping)."
[void]$sb.Append($r5)
$r6 = Emit-NestedSub3 "ORDINARIES_DATA" "ordinaries" "data" "Ordinary placement metadata (JS ordinaries.data)."
[void]$sb.Append($r6)
$r7 = Emit-NestedSub "POSITIONS_DIVISIONS" "positions" "divisions" "Charge positions inside divisions (JS positions.divisions)."
[void]$sb.Append($r7)
$r8 = Emit-Nested "SHIELDS" "shields" "Shield shape pools (JS shields)."
[void]$sb.Append($r8)

# --- charges: mixed body --------------------------------------------------
# types/single/semy live INSIDE charges; extract via sub-tables:
function Emit-ChargesPart([string]$key, [string]$rustName, [string]$doc) {
    $body = Get-SubTable "charges" $key
    $pairs = (Convert-Entries $body | ForEach-Object {
        ('    ("{0}", {1}),' -f $_.key, (Weight $_.value))
    }) -join "`n"
    return "// $doc`npub const ${rustName}: &[(&str, u32)] = &[`n$pairs`n];`n"
}
$r9 = Emit-ChargesPart "types" "CHARGES_TYPES" "Charge group selection pool (JS charges.types)."
[void]$sb.Append($r9)
$r10 = Emit-ChargesPart "single" "CHARGES_SINGLE" "Single-charge group pool (JS charges.single)."
[void]$sb.Append($r10)
$r11 = Emit-ChargesPart "semy" "CHARGES_SEMY" "Semy group pool (JS charges.semy)."
[void]$sb.Append($r11)
$r12 = Emit-GroupsFromMixed "CHARGE_GROUPS" "charges" @("types", "single", "semy", "data") "Weighted specific charges per group (JS charges.<group>)."
[void]$sb.Append($r12)

# --- charge metadata ------------------------------------------------------
$cdBody = Get-TableBody $js "chargeData"
$rows = @()
foreach ($part in (Split-TopLevel $cdBody)) {
    $trimmed = $part.Trim()
    if ($trimmed.Length -eq 0) { continue }
    $colon = $trimmed.IndexOf(':')
    if ($colon -lt 0) { continue }
    $name = $trimmed.Substring(0, $colon).Trim().Trim('"')
    $meta = $trimmed.Substring($colon + 1).Trim().Trim('{', '}', ' ', ',', "`r", "`n")
    $colors = 1; $natural = ""; $positions = ""; $sinister = $false; $reversed = $false
    foreach ($entry in (Split-TopLevel $meta)) {
        $e = $entry.Trim()
        if ($e.Length -eq 0) { continue }
        $ci = $e.IndexOf(':')
        $ek = $e.Substring(0, $ci).Trim(); $ev = $e.Substring($ci + 1).Trim()
        switch ($ek) {
            'colors' { $colors = [int]$ev }
            'natural' { $natural = $ev.Trim("'`"") }
            'positions' { $positions = ($ev -replace '\s', '') }
            'sinister' { $sinister = ($ev -eq 'true') }
            'reversed' { $reversed = ($ev -eq 'true') }
        }
    }
    $posPairs = ""
    if ($positions.Length -gt 0) {
        $posInner = $positions.Trim('{', '}')
        $posPairs = (Split-TopLevel $posInner | ForEach-Object {
            $p = $_.Trim(); $pci = $p.IndexOf(':')
            ('("{0}",{1})' -f $p.Substring(0, $pci).Trim(), $p.Substring($pci + 1).Trim())
        }) -join ", "
        $posPairs = "Some(&[$posPairs])"
    } else {
        $posPairs = "None"
    }
    $natOut = if ($natural.Length -gt 0) { "Some(`"$natural`")" } else { "None" }
    $rows += ('    ChargeData {{ name: "{0}", colors: {1}, natural: {2}, positions: {3}, sinister: {4}, reversed: {5} }},' -f `
        $name, $colors, $natOut, $posPairs, ($sinister ? 'true' : 'false'), ($reversed ? 'true' : 'false'))
}
[void]$sb.AppendLine("/// Per-charge metadata (JS chargeData / charges.data).")
[void]$sb.AppendLine("pub struct ChargeData {")
[void]$sb.AppendLine("    pub name: &'static str,")
[void]$sb.AppendLine("    pub colors: u8,")
[void]$sb.AppendLine("    pub natural: Option<&'static str>,")
[void]$sb.AppendLine("    pub positions: Option<&'static [(&'static str, u32)]>,")
[void]$sb.AppendLine("    pub sinister: bool,")
[void]$sb.AppendLine("    pub reversed: bool,")
[void]$sb.AppendLine("}")
[void]$sb.AppendLine("pub const CHARGE_DATA: &[ChargeData] = &[" + ($rows -join "`n") + "];`n")

[System.IO.File]::WriteAllText($Output, $sb.ToString())
Write-Host "wrote $Output with $($rows.Count) charge rows"
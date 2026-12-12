# Use a gameplay-only PresentMon capture. Separate swap chains have independent clocks.
[CmdletBinding()]
param(
    [Parameter(Mandatory, Position = 0)]
    [string]$Csv,
    [string]$Application = 'vodka.exe',
    [ValidateRange(1, 1000)]
    [int]$TargetFps = 120
)
$ErrorActionPreference = 'Stop'
$rows = @(Import-Csv -LiteralPath $Csv | Where-Object { $_.Application -eq $Application })
if (!$rows.Count) { throw "No frames for $Application in this capture." }
$columns = $rows[0].PSObject.Properties.Name
foreach ($column in 'ProcessID', 'SwapChainAddress', 'DisplayedTime') {
    if ($columns -notcontains $column) { throw "Missing $column. Use PresentMon with display tracking enabled." }
}

function Get-PositiveTimes($Frames, $Column) {
    $culture = [Globalization.CultureInfo]::InvariantCulture
    foreach ($row in $Frames) {
        $raw = $row.$Column
        if (!$raw -or $raw -eq 'NA') { continue }
        $value = [double]::Parse($raw, [Globalization.NumberStyles]::Float, $culture)
        if ($value -gt 0 -and ![double]::IsInfinity($value)) { $value }
    }
}

function Get-PercentileMs($Sorted, $Fraction) {
    if ($Sorted.Count) {
        $index = [int][math]::Ceiling($Sorted.Count * $Fraction) - 1
        [math]::Round($Sorted[$index], 3)
    }
}

$reported = 0
foreach ($group in ($rows | Group-Object -Property ProcessID, SwapChainAddress)) {
    $frames = $group.Group
    $times = @(Get-PositiveTimes $frames 'DisplayedTime' | Sort-Object)
    if (!$times.Count) { continue }
    $reported++
    $clicks = @(Get-PositiveTimes $frames 'MsClickToPhotonLatency' | Sort-Object)
    $durations = $times | Measure-Object -Sum -Maximum
    $overBudget = 0
    $hitches = 0
    foreach ($ms in $times) {
        if ($ms * $TargetFps -gt 1000) { $overBudget++ }
        if ($ms * $TargetFps -gt 2000) { $hitches++ }
    }
    $low = if ($times.Count -ge 100) {
        $count = [int][math]::Ceiling($times.Count / 100)
        $tail = $times | Select-Object -Last $count | Measure-Object -Average
        [math]::Round(1000 / $tail.Average, 2)
    }
    $types = if ($columns -contains 'FrameType') {
        ($frames | Group-Object FrameType | ForEach-Object { "$($_.Name)=$($_.Count)" }) -join ', '
    }
    [pscustomobject]@{
        ProcessID = $frames[0].ProcessID
        SwapChain = $frames[0].SwapChainAddress
        FrameTypesInCapture = $types
        DisplaySamples = $times.Count
        ExcludedRows = $frames.Count - $times.Count
        Seconds = [math]::Round($durations.Sum / 1000, 3)
        ObservedFPS = [math]::Round(1000 * $times.Count / $durations.Sum, 2)
        DisplayTargetFPS = $TargetFps
        OverTargetBudget = $overBudget
        OverTwoTargetTicks = $hitches
        Low1PercentFPS = $low
        MedianMs = Get-PercentileMs $times 0.5
        P95Ms = Get-PercentileMs $times 0.95
        P99Ms = Get-PercentileMs $times 0.99
        LongestMs = $durations.Maximum
        ClickLatencyColumnPresent = $columns -contains 'MsClickToPhotonLatency'
        ClickSamples = $clicks.Count
        MedianClickToPhotonMs = Get-PercentileMs $clicks 0.5
    }
}
if (!$reported) { throw 'No positive display durations. Check the capture settings.' }
Write-Warning 'Compare observed FPS with the Streamline log. A capture can omit driver-generated frames.'

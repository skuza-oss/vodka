<#
.SYNOPSIS
Checks, and with -Install installs, what building VODKA from source needs.
.DESCRIPTION
Run it before a long build: it finds a missing compiler, SDK or tool in seconds rather than after
minutes of compiling. It prints what it found and fails (exit code 1) naming each missing part
and how to get it. scripts/build-release.ps1 runs it before building.

-Toolchain msvc (the default, and what releases are built with) needs Visual Studio, Build Tools
or any edition, with the x64 C++ tools and a Windows 10/11 SDK. -Toolchain gnu needs MinGW-w64
instead: gcc, g++, binutils (dlltool, ar) and its CRT's libuuid.a, on PATH or in an MSYS2
installation in any folder. Both need Git, DXC for the replacement shaders, and rustup with this
checkout's Rust release for that host. -Launcher adds Node.js and pnpm.

rust-toolchain.toml names the release but no host, so rustup takes the release for its default
host, which can be GNU even with Visual Studio installed: a plain `cargo build` then builds for
windows-gnu. The script checks for <release>-x86_64-pc-windows-<toolchain> itself and prints the
command that builds with it.

Without -Install, nothing outside this PowerShell session changes: the script puts tool folders
it found off PATH (an MSYS2 environment, say) on this session's PATH and sets DXC, so a build
started from the same session finds them. The persistent PATH is left alone.

-Install installs only what is missing, from official sources: winget packages, rustup, and
MSYS2's pacman. Installers that need administrator rights ask for them (UAC) themselves; the
script never elevates itself, so run it elevated where nobody can answer UAC (CI). Run again,
it installs nothing that is already there.
.PARAMETER Toolchain
msvc (default) or gnu.
.PARAMETER Launcher
Also checks what building the launcher needs: Node.js and pnpm. WebView2 is only reported: the
launcher needs it to run, not to build.
.PARAMETER Install
Installs what is missing.
.PARAMETER MsysRoot
The MSYS2 folder to use for -Toolchain gnu when it is not found on its own (on PATH, from its
installer's registry entry, as <drive>:\msys64, or under Scoop or Chocolatey).
.PARAMETER PassThru
Returns what was found (Rust toolchain, target, DXC, pnpm command) as an object.
.EXAMPLE
.\scripts\build-deps.ps1
.EXAMPLE
.\scripts\build-deps.ps1 -Toolchain gnu -Install
#>
[CmdletBinding()]
param(
    [ValidateSet('msvc', 'gnu')]
    [string]$Toolchain = 'msvc',
    [switch]$Launcher,
    [switch]$Install,
    [string]$MsysRoot,
    [switch]$PassThru,
    [switch]$Help
)

$ErrorActionPreference = 'Stop'
if ($Help) {
    Get-Help $PSCommandPath -Detailed
    return
}

$repo = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '..')).FullName
$triple = "x86_64-pc-windows-$Toolchain"
$missing = New-Object Collections.Generic.List[string]
$notes = New-Object Collections.Generic.List[string]

# A program's standard output, or nothing if it cannot start or fails. Its error output is
# dropped: Windows PowerShell would turn each line of it into an error record.
function Invoke-Quiet([string]$Program, [string[]]$Arguments) {
    $ErrorActionPreference = 'Continue'
    try {
        $output = & $Program @Arguments 2>$null
        if ($LASTEXITCODE -eq 0) { return $output }
    } catch {
    }
}

# rustup, run outside the checkout: inside it rust-toolchain.toml makes rustup resolve, and
# depending on its version install, the checkout's toolchain just to answer.
function Invoke-Rustup([string[]]$Arguments) {
    Push-Location -LiteralPath ([IO.Path]::GetTempPath())
    try {
        Invoke-Quiet 'rustup' $Arguments
    } finally {
        Pop-Location
    }
}

# Puts a folder first on this session's PATH, ahead of other copies of its programs.
function Add-SessionPath([string]$Folder) {
    $others = @($env:Path -split ';' | Where-Object { $_ -and $_.TrimEnd('\') -ne $Folder.TrimEnd('\') })
    $env:Path = (@($Folder) + $others) -join ';'
    $notes.Add("PATH of this session starts with $Folder")
}

# Adds the folders an installer put on the persistent PATH to this session's, after its own.
function Update-SessionPath {
    $have = @{}
    foreach ($entry in $env:Path -split ';') {
        if ($entry) { $have[$entry.TrimEnd('\').ToLowerInvariant()] = $true }
    }
    $new = foreach ($scope in 'Machine', 'User') {
        foreach ($entry in [Environment]::GetEnvironmentVariable('Path', $scope) -split ';') {
            $entry = [Environment]::ExpandEnvironmentVariables($entry)
            $key = $entry.TrimEnd('\').ToLowerInvariant()
            if ($entry -and -not $have.ContainsKey($key)) {
                $have[$key] = $true
                $entry
            }
        }
    }
    if ($new) { $env:Path = (@($env:Path) + @($new)) -join ';' }
}

# A program on PATH, else in one of the folders (which then goes on this session's PATH).
function Find-Program([string]$Name, [string[]]$Folders) {
    $command = Get-Command -Name $Name -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if ($command) { return $command.Source }
    foreach ($folder in $Folders) {
        if ($folder -and (Test-Path -LiteralPath (Join-Path $folder $Name) -PathType Leaf)) {
            Add-SessionPath $folder
            return Join-Path $folder $Name
        }
    }
}

function Install-WingetPackage([string]$Id, [string[]]$Arguments = @()) {
    if (-not (Get-Command -Name winget -CommandType Application -ErrorAction SilentlyContinue)) {
        throw "winget (App Installer) is not available to install $Id."
    }
    $all = @('install', '--id', $Id, '--exact', '--source', 'winget', '--accept-package-agreements',
        '--accept-source-agreements', '--disable-interactivity') + $Arguments
    Write-Host "    > winget $($all -join ' ')"
    $ErrorActionPreference = 'Continue'
    & winget @all | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "winget could not install $Id (exit code $LASTEXITCODE)." }
}

# Checks one dependency. $Find returns what it found (shown) or nothing; when it finds nothing
# and -Install was given, $Setup installs the dependency and $Find runs again.
function Test-Dependency([string]$Name, [scriptblock]$Find, [scriptblock]$Setup, [string]$Fix) {
    $found = & $Find
    if (-not $found) {
        # (perhaps installed after this session started, on the persistent PATH only)
        Update-SessionPath
        $found = & $Find
    }
    if (-not $found -and $Install -and $Setup) {
        Write-Host "  [install] $Name"
        # (installers report progress on stderr: they are judged by their exit codes)
        $ErrorActionPreference = 'Continue'
        try {
            & $Setup | Out-Host
        } catch {
            Write-Host "    $($_.Exception.Message)" -ForegroundColor Red
        }
        Update-SessionPath
        $found = & $Find
    }
    if ($found) {
        Write-Host ('  [ok]      {0,-24} {1}' -f $Name, @($found)[0])
    } else {
        Write-Host ('  [missing] {0}' -f $Name) -ForegroundColor Yellow
        Write-Host "            $Fix"
        $missing.Add($Name)
    }
}

# --- Visual C++ and the Windows SDK (msvc)

$vsComponents = '--add Microsoft.VisualStudio.Workload.VCTools ' +
    '--add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 ' +
    '--add Microsoft.VisualStudio.Component.Windows11SDK.26100'

# The newest Visual Studio with the x64 C++ tools (and their version).
function Find-VisualCpp {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (-not (Test-Path -LiteralPath $vswhere -PathType Leaf)) { return }
    $instances = Invoke-Quiet $vswhere @('-products', '*', '-prerelease', '-sort', '-requires',
        'Microsoft.VisualStudio.Component.VC.Tools.x86.x64', '-property', 'installationPath')
    foreach ($instance in @($instances | Where-Object { $_ })) {
        $tools = @(Get-ChildItem -LiteralPath (Join-Path $instance 'VC\Tools\MSVC') -Directory -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -match '^\d+\.\d+\.\d+$' -and
                (Test-Path -LiteralPath (Join-Path $_.FullName 'bin\Hostx64\x64\cl.exe') -PathType Leaf) } |
            Sort-Object { [version]$_.Name } -Descending)
        if ($tools) { return "$instance (MSVC $($tools[0].Name))" }
    }
}

# Windows Kits roots: where the registry says, then the default folder.
function Get-WindowsKitsRoots {
    $roots = foreach ($key in 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots',
        'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows Kits\Installed Roots') {
        (Get-ItemProperty -Path $key -Name KitsRoot10 -ErrorAction SilentlyContinue).KitsRoot10
    }
    @(@($roots) + (Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10') |
        Where-Object { $_ } | ForEach-Object { $_.TrimEnd('\') } | Select-Object -Unique)
}

# The newest Windows 10/11 SDK with the x64 libraries and the D3D12 headers.
function Find-WindowsSdk {
    foreach ($root in Get-WindowsKitsRoots) {
        $versions = Get-ChildItem -LiteralPath (Join-Path $root 'Lib') -Directory -ErrorAction SilentlyContinue |
            Where-Object Name -Match '^10\.\d+\.\d+\.\d+$' |
            Sort-Object { [version]$_.Name } -Descending
        foreach ($version in $versions) {
            $files = @("Lib\$($version.Name)\um\x64\kernel32.lib", "Lib\$($version.Name)\ucrt\x64\ucrt.lib",
                "Include\$($version.Name)\um\d3d12.h")
            if (-not ($files | Where-Object { -not (Test-Path -LiteralPath (Join-Path $root $_) -PathType Leaf) })) {
                return "$root ($($version.Name))"
            }
        }
    }
}

# --- DXC (as scripts/build-release.ps1 looked for it: DXC, the Windows Kits, the Vulkan SDK, PATH)

function Find-Dxc {
    if ($env:DXC) {
        # (a blank name makes Get-Command throw rather than find nothing)
        $command = if ($env:DXC.Trim()) {
            Get-Command -Name $env:DXC -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        }
        if ($command) { return $command.Source }
        return
    }
    $searches = @(foreach ($root in Get-WindowsKitsRoots) { , @((Join-Path $root 'bin'), 'x64\dxc.exe') }) +
        , @('C:\VulkanSDK', 'Bin\dxc.exe')
    foreach ($search in $searches) {
        $versions = Get-ChildItem -LiteralPath $search[0] -Directory -ErrorAction SilentlyContinue |
            Where-Object Name -Match '^\d+\.\d+(\.\d+){0,2}$' |
            Sort-Object { [version]$_.Name } -Descending
        foreach ($version in $versions) {
            $candidate = Join-Path $version.FullName $search[1]
            if (Test-Path -LiteralPath $candidate -PathType Leaf) { return $candidate }
        }
    }
    $command = Get-Command -Name dxc.exe -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if ($command) { return $command.Source }
}

# --- MinGW-w64 (gnu)

$msysPackages = 'mingw-w64-ucrt-x86_64-gcc mingw-w64-ucrt-x86_64-binutils'

# MSYS2 installations: -MsysRoot, the installer's registry entries, <drive>:\msys64 on fixed
# drives, Scoop's and Chocolatey's folders.
function Get-MsysRoots {
    $roots = New-Object Collections.Generic.List[string]
    if ($MsysRoot) { $roots.Add($MsysRoot) }
    foreach ($key in 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall',
        'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall',
        'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall') {
        foreach ($item in Get-ChildItem -Path $key -ErrorAction SilentlyContinue) {
            $entry = Get-ItemProperty -LiteralPath $item.PSPath -ErrorAction SilentlyContinue
            if ($entry.DisplayName -match '^MSYS2\b' -and $entry.InstallLocation) { $roots.Add($entry.InstallLocation) }
        }
    }
    foreach ($drive in [IO.DriveInfo]::GetDrives()) {
        if ($drive.DriveType -eq 'Fixed' -and $drive.IsReady) { $roots.Add((Join-Path $drive.RootDirectory.FullName 'msys64')) }
    }
    $roots.Add((Join-Path $env:USERPROFILE 'scoop\apps\msys2\current'))
    $roots.Add((Join-Path $env:SystemDrive 'tools\msys64'))
    $roots | Where-Object { Test-Path -LiteralPath (Join-Path $_ 'usr\bin\bash.exe') -PathType Leaf } |
        ForEach-Object { (Get-Item -LiteralPath $_).FullName.TrimEnd('\') } | Select-Object -Unique
}

# A MinGW-w64 bin folder that builds VODKA: x86_64 gcc and g++, dlltool and ar beside them, and
# a libuuid.a that gcc finds (crates/larp-gpu/build.rs links it).
function Test-MinGwBin([string]$Bin) {
    foreach ($tool in 'gcc.exe', 'g++.exe', 'dlltool.exe', 'ar.exe') {
        if (-not (Test-Path -LiteralPath (Join-Path $Bin $tool) -PathType Leaf)) { return }
    }
    $gcc = Join-Path $Bin 'gcc.exe'
    if ("$(Invoke-Quiet $gcc @('-dumpmachine'))".Trim() -ne 'x86_64-w64-mingw32') { return }
    $uuid = "$(Invoke-Quiet $gcc @('-print-file-name=libuuid.a'))".Trim()
    if (-not $uuid -or -not [IO.Path]::IsPathRooted($uuid) -or -not (Test-Path -LiteralPath $uuid -PathType Leaf)) { return }
    "$Bin (gcc $("$(Invoke-Quiet $gcc @('-dumpfullversion'))".Trim()))"
}

function Find-MinGw {
    $gcc = Get-Command -Name gcc.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($gcc) {
        $found = Test-MinGwBin (Split-Path -Parent $gcc.Source)
        if ($found) { return $found }
    }
    foreach ($root in Get-MsysRoots) {
        foreach ($environment in 'ucrt64', 'mingw64') {
            $found = Test-MinGwBin (Join-Path $root "$environment\bin")
            if ($found) {
                if ($gcc) { $notes.Add("Skipped $($gcc.Source): not a complete x86_64 MinGW-w64 toolchain") }
                Add-SessionPath (Join-Path $root "$environment\bin")
                return $found
            }
        }
    }
}

# Runs a command in an MSYS2 login shell (which also completes a new installation's set-up).
function Invoke-Msys([string]$Root, [string]$Command) {
    $bash = Join-Path $Root 'usr\bin\bash.exe'
    Write-Host "    > $bash -lc '$Command'"
    $saved = @{ MSYSTEM = $env:MSYSTEM; CHERE_INVOKING = $env:CHERE_INVOKING }
    $env:MSYSTEM = 'MSYS'
    $env:CHERE_INVOKING = '1'
    $ErrorActionPreference = 'Continue'
    try {
        & $bash -lc $Command | Out-Host
        if ($LASTEXITCODE -ne 0) { throw "MSYS2 '$Command' failed with exit code $LASTEXITCODE." }
    } finally {
        $env:MSYSTEM = $saved.MSYSTEM
        $env:CHERE_INVOKING = $saved.CHERE_INVOKING
    }
}

# Installs MSYS2 if there is none, then its UCRT64 gcc (with binutils and the CRT). An existing
# MSYS2 is not upgraded: that is its owner's call.
function Install-MinGw {
    $root = Get-MsysRoots | Select-Object -First 1
    if (-not $root) {
        Install-WingetPackage 'MSYS2.MSYS2'
        $root = Get-MsysRoots | Select-Object -First 1
        if (-not $root) { throw 'MSYS2 was installed but not found: pass its folder as -MsysRoot.' }
        # A new installation updates itself first; the first run may only update the core.
        Invoke-Msys $root 'pacman --noconfirm -Syuu'
        Invoke-Msys $root 'pacman --noconfirm -Syuu'
    }
    try {
        Invoke-Msys $root "pacman -S --needed --noconfirm $msysPackages"
    } catch {
        throw "$($_.Exception.Message) If its package database is out of date, update MSYS2 first " +
            "('$root\usr\bin\bash.exe' -lc 'pacman -Syu') and run this again."
    }
}

# --- Checks

$what = if ($Launcher) { "$Toolchain toolchain and launcher" } else { "$Toolchain toolchain" }
Write-Host "Build dependencies ($what):"

Test-Dependency 'Git' {
    $git = Find-Program 'git.exe' @((Join-Path $env:ProgramFiles 'Git\cmd'))
    if ($git) { Invoke-Quiet $git @('--version') }
} { Install-WingetPackage 'Git.Git' } 'winget install --id Git.Git --exact  (or https://git-scm.com/download/win)'

if ($Toolchain -eq 'msvc') {
    Test-Dependency 'Visual C++ x64 tools' { Find-VisualCpp } {
        Install-WingetPackage 'Microsoft.VisualStudio.2022.BuildTools' @('--override', "--wait --passive --norestart $vsComponents")
    } ("winget install --id Microsoft.VisualStudio.2022.BuildTools --exact --override `"--wait --passive $vsComponents`"" +
        '  (an installed Visual Studio: Visual Studio Installer > Modify > Desktop development with C++)')
    Test-Dependency 'Windows SDK' { Find-WindowsSdk } { Install-WingetPackage 'Microsoft.WindowsSDK.10.0.26100' } `
        'winget install --id Microsoft.WindowsSDK.10.0.26100 --exact  (or add a Windows 11 SDK in Visual Studio Installer)'
} else {
    Test-Dependency 'MinGW-w64 (gcc, g++)' { Find-MinGw } { Install-MinGw } `
        ("MSYS2 (winget install --id MSYS2.MSYS2 --exact), then in it: pacman -S --needed $msysPackages" +
        '  (another folder: -MsysRoot; another MinGW-w64: put its bin folder first on PATH)')
}

$dxcFix = if ($env:DXC) { "DXC is set to '$env:DXC', which could not be run: correct or clear it." } else {
    'winget install --id Microsoft.WindowsSDK.10.0.26100 --exact  (or the Vulkan SDK, or set DXC to dxc.exe)'
}
$dxc = $null
Test-Dependency 'DXC' {
    $candidate = Find-Dxc
    if ($candidate -and (Invoke-Quiet $candidate @('-help'))) {
        $script:dxc = $candidate
        $candidate
    }
} { if (-not $env:DXC) { Install-WingetPackage 'Microsoft.WindowsSDK.10.0.26100' } } $dxcFix
if ($dxc -and $env:DXC -ne $dxc) {
    $env:DXC = $dxc
    $notes.Add("DXC=$dxc in this session")
}

$cargoBin = if ($env:CARGO_HOME) { Join-Path $env:CARGO_HOME 'bin' } else { Join-Path $env:USERPROFILE '.cargo\bin' }
Test-Dependency 'rustup' {
    $rustup = Find-Program 'rustup.exe' @($cargoBin)
    if ($rustup) { Invoke-Rustup @('--version') | Select-Object -First 1 }
} {
    Install-WingetPackage 'Rustlang.Rustup' @('--override', "-y --default-host $triple --default-toolchain none --profile minimal")
} 'winget install --id Rustlang.Rustup --exact  (or https://rustup.rs)'

# The release rust-toolchain.toml names, for this host (a host it names itself is replaced).
$toolchainFile = Get-Content -Raw -LiteralPath (Join-Path $repo 'rust-toolchain.toml')
$channel = [regex]::Match($toolchainFile, '(?m)^\s*channel\s*=\s*"([^"]+)"').Groups[1].Value -replace
    '-(x86_64|i686|aarch64)-pc-windows-(msvc|gnu|gnullvm)$', ''
if (-not $channel) { throw "rust-toolchain.toml names no channel." }
$rustToolchain = "$channel-$triple"
Test-Dependency "Rust $rustToolchain" {
    if (Get-Command -Name rustup -CommandType Application -ErrorAction SilentlyContinue) {
        $pattern = '^' + [regex]::Escape($rustToolchain) + '(\s|$)'
        if (@(Invoke-Rustup @('toolchain', 'list')) -match $pattern) {
            $cargo = Invoke-Rustup @('run', $rustToolchain, 'cargo', '--version')
            if ($cargo) { Invoke-Rustup @('run', $rustToolchain, 'rustc', '--version') }
        }
    }
} {
    & rustup toolchain install $rustToolchain --profile minimal --no-self-update
    if ($LASTEXITCODE -ne 0) { throw "rustup could not install $rustToolchain (exit code $LASTEXITCODE)." }
} "rustup toolchain install $rustToolchain --profile minimal"

if ($Launcher) {
    Test-Dependency 'Node.js 20.19+' {
        $node = Find-Program 'node.exe' @((Join-Path $env:ProgramFiles 'nodejs'))
        $version = if ($node) { "$(Invoke-Quiet $node @('--version'))".Trim() }
        if ($version -match '^v(\d+)\.(\d+)\.' -and [version]"$($Matches[1]).$($Matches[2])" -ge [version]'20.19') {
            "node $version"
        }
    } { Install-WingetPackage 'OpenJS.NodeJS.LTS' } 'winget install --id OpenJS.NodeJS.LTS --exact  (Vite 7 needs Node.js 20.19 or later)'

    # pnpm itself, else Node's corepack (bundled up to Node.js 24) running it.
    $pnpm = $null
    Test-Dependency 'pnpm' {
        foreach ($command in @(, @('pnpm')) + , @('corepack', 'pnpm')) {
            if (-not (Get-Command -Name $command[0] -ErrorAction SilentlyContinue)) { continue }
            $saved = $env:COREPACK_ENABLE_DOWNLOAD_PROMPT
            $env:COREPACK_ENABLE_DOWNLOAD_PROMPT = '0'
            try {
                $version = Invoke-Quiet $command[0] @(@($command | Select-Object -Skip 1) + '--version')
            } finally {
                $env:COREPACK_ENABLE_DOWNLOAD_PROMPT = $saved
            }
            if ($version) {
                $script:pnpm = $command
                return "$($command -join ' ') $("$version".Trim())"
            }
        }
    } { Install-WingetPackage 'pnpm.pnpm' } 'winget install --id pnpm.pnpm --exact  (or: npm install --global pnpm)'

    $webView2 = foreach ($key in 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
        'HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
        'HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}') {
        (Get-ItemProperty -Path $key -Name pv -ErrorAction SilentlyContinue).pv | Where-Object { $_ -and $_ -ne '0.0.0.0' }
    }
    if ($webView2) {
        Write-Host ('  [ok]      {0,-24} {1}' -f 'WebView2 Runtime', @($webView2)[0])
    } else {
        Write-Host '  [note]    WebView2 Runtime not found: the launcher needs it to run (not to build).' -ForegroundColor Yellow
        Write-Host '            winget install --id Microsoft.EdgeWebView2Runtime --exact'
    }
}

# rustup builds a plain `cargo build` here with the release for its default host.
if (Get-Command -Name rustup -CommandType Application -ErrorAction SilentlyContinue) {
    $defaultHost = [regex]::Match("$(Invoke-Rustup @('show') | Out-String)", '(?m)^Default host:\s*(\S+)').Groups[1].Value
    if ($defaultHost -and $defaultHost -ne $triple) {
        $notes.Add("rustup's default host is $defaultHost, so a plain 'cargo build' here builds with " +
            "$channel-$defaultHost; name $rustToolchain as below (or: rustup set default-host $triple)")
    }
}

foreach ($note in $notes) { Write-Host "  [note]    $note" }

if ($missing.Count) {
    $advice = if ($Install) { 'See the messages above.' } else { 'Run again with -Install to install them, or install them as shown.' }
    throw "Missing build dependencies: $($missing -join ', '). $advice"
}

if ($PassThru) {
    [pscustomobject]@{ Toolchain = $rustToolchain; Target = $triple; Dxc = $dxc; Pnpm = $pnpm }
} else {
    Write-Host ''
    Write-Host 'Ready. From this session, build vodka.exe with:'
    Write-Host "  `$env:RUSTFLAGS = '-C target-cpu=x86-64-v3'"
    Write-Host "  cargo +$rustToolchain build --release --locked -p larp --target $triple"
    if ($Toolchain -eq 'msvc') { Write-Host 'or package a release with .\scripts\build-release.ps1' }
}

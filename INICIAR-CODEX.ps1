Set-Location 'C:\Projetos\HAM-VODKA-Lite'
$env:Path = 'C:\Program Files\nodejs;C:\Users\jefte\AppData\Roaming\npm;' + $env:Path
$OutputEncoding = New-Object System.Text.UTF8Encoding
Get-Content '.\MISSAO-20FPS.txt' -Raw -Encoding UTF8 |
& 'C:\Users\jefte\AppData\Roaming\npm\codex.cmd' exec --sandbox workspace-write --approve-for-me --color never -o RELATORIO-FINAL.md - *> codex-automatico.log

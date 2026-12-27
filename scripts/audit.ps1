# Send only published dependency names and versions to OSV. No paths or user data.
. "$PSScriptRoot\env.ps1"
$triples = @('x86_64-pc-windows-msvc','x86_64-apple-darwin','aarch64-apple-darwin')
$packages = foreach ($triple in $triples) {
    cargo tree --locked --target $triple --prefix none --format '{p}' -e normal,build
    if ($LASTEXITCODE -ne 0) { throw 'cargo tree failed' }
}
$items = @($packages | ForEach-Object {
    if ($_ -match '^([a-z0-9_+\-\.]+) v([^ ]+)' -and $Matches[1] -ne 'everythingcli') {
        "$($Matches[1]) $($Matches[2])"
    }
} | Sort-Object -Unique)
if (!$items.Count) { throw 'No dependencies to audit' }
$observations = @()
for ($i=0; $i -lt $items.Count; $i+=45) {
    $slice = $items[$i..([Math]::Min($items.Count-1, $i+44))]
    $queries = @($slice | ForEach-Object {
        $name,$version = $_.Split(' ')
        @{package=@{name=$name;ecosystem='crates.io'};version=$version}
    })
    $body = @{queries=$queries} | ConvertTo-Json -Depth 6 -Compress
    $batch = Invoke-RestMethod -Method Post -Uri 'https://api.osv.dev/v1/querybatch' -ContentType 'application/json' -Body $body -TimeoutSec 40 -MaximumRetryCount 2 -RetryIntervalSec 2
    if ($batch.results.Count -ne $queries.Count) {throw 'OSV batch result incomplete'}
    for ($j=0; $j -lt $queries.Count; $j++){
        $result = $batch.results[$j]
        if ($result.next_page_token) { throw 'Incomplete OSV results' }
        $observations += [ordered]@{package=$slice[$j];vulns=@($result.vulns | Where-Object {$_})}
    }
}
$hits = @($observations | Where-Object { $_.vulns.Count -gt 0 })
$dir = New-Item -ItemType Directory -Force -Path reports
[ordered]@{date=(Get-Date -Format o);targets=$triples;source='https://api.osv.dev/v1/querybatch';packages=$items.Count;flagged=$hits.Count;results=$observations} | ConvertTo-Json -Depth 7 | Set-Content "$dir\dependencies.json"
"OSV: $($items.Count) public crates, $($hits.Count) flagged"
if ($hits.Count) { $hits | ConvertTo-Json -Depth 6; throw 'Review OSV report' }

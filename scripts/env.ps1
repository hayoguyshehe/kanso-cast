$vcRoot = 'C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Tools\MSVC\14.29.30133'
$sdkRoot = 'C:\Program Files (x86)\Windows Kits\10'
$sdkVer = '10.0.22000.0'

if (Test-Path "$env:USERPROFILE\.cargo\bin") {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
}

if ((Test-Path $vcRoot) -and (Test-Path "$sdkRoot\Lib\$sdkVer")) {
    $env:PATH = "$vcRoot\bin\Hostx64\x64;$sdkRoot\bin\$sdkVer\x64;$env:PATH"
    $env:LIB = "$vcRoot\lib\x64;$sdkRoot\Lib\$sdkVer\ucrt\x64;$sdkRoot\Lib\$sdkVer\um\x64"
    $env:INCLUDE = "$vcRoot\include;$sdkRoot\Include\$sdkVer\ucrt;$sdkRoot\Include\$sdkVer\um;$sdkRoot\Include\$sdkVer\shared"
}

<#
Continuous integration for the Windows experiment kit: feeds the kit's
redaction the strings that leaked during its review, and checks the title
description, with no test framework. Each leak string goes through every
route to a results file: the value by value last pass (as a value and as a
key), the whole text fallback over the JSON, and Write-ResultFile itself.
The identifying environment values are set to invented ones for this
process only, and restored at the end. Exits with 1 if anything leaks or a
kept value is changed. Writes only into a new folder under the temporary
folder, which is deleted at the end.

    powershell.exe -NoProfile -File tests\Test-KitFunctions.ps1
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'ExperimentKitCommon.ps1')

$failures = @()

# Invented identifying values, all ending in a marker no placeholder holds.
$inventedEnvironment = [ordered]@{
    USERNAME = 'jdoe-kitcheck'
    # A profile folder named apart from the user name, as after a rename,
    # so only the path rule can catch it.
    USERPROFILE = 'C:\Users\jd-profkit'
    # Unlike the DNS domain's label, so each has a case only it catches.
    USERDOMAIN = 'FABKITDOM'
    USERDNSDOMAIN = 'corp.fabrikamkitcheck.example'
    COMPUTERNAME = 'LAPTOP-KITCHECK'
    LOGONSERVER = '\\DC-KITCHECK'
    OneDriveCommercial = 'C:\Users\jd-profkit\OneDrive - Fabrikam Kitcheck'
}
$savedEnvironment = @{}
foreach ($variableName in @($inventedEnvironment.get_Keys())) {
    $savedEnvironment[$variableName] = [System.Environment]::GetEnvironmentVariable($variableName, 'Process')
    [System.Environment]::SetEnvironmentVariable($variableName, $inventedEnvironment[$variableName], 'Process')
}
$script:IdentifyingValuesForNames = $null

# Each leak case: the text, and what must not survive it (matched without case).
$leakCases = @(
    @{ Name = 'a domain'; Text = 'Homepage https://intranet.contoso.example/start and contoso.example'; Forbidden = @('contoso') },
    @{ Name = 'the DNS domain and its long label'; Text = 'joined to corp.fabrikamkitcheck.example as FABRIKAMKITCHECK'; Forbidden = @('fabrikamkitcheck') },
    @{ Name = 'a single label host after a scheme'; Text = 'install from http://pkgsrv01/ext.xpi or https://appserver/*'; Forbidden = @('pkgsrv01', 'appserver') },
    @{ Name = 'an address after a scheme'; Text = 'https://10.1.2.3/updates.xml'; Forbidden = @('10.1.2.3') },
    @{ Name = 'an Entra SID'; Text = 'owner S-1-12-1-1234567890-1234567890-1234567890-1234567890'; Forbidden = @('1234567890') },
    @{ Name = 'a domain account SID'; Text = 'owner S-1-5-21-111-222-333-1001'; Forbidden = @('111-222-333') },
    @{ Name = 'a UNC path'; Text = '\\fileserver\apps\installer.msi'; Forbidden = @('fileserver') },
    @{ Name = 'an escaped UNC path in JSON'; Text = '{"Install":["\\\\pkgsrv02\\addons\\x.xpi"]}'; Forbidden = @('pkgsrv02') },
    @{ Name = 'a user profile path'; Text = 'C:\Users\jdoe-kitcheck\AppData\Local\Temp\x.json'; Forbidden = @('jdoe-kitcheck') },
    @{ Name = 'a user profile path in other case'; Text = 'c:\users\JDOE-KITCHECK\Desktop'; Forbidden = @('jdoe-kitcheck') },
    @{ Name = 'a OneDrive for Business folder'; Text = 'C:\Users\someone\OneDrive - Fabrikam Kitcheck\notes'; Forbidden = @('Fabrikam Kitcheck') },
    @{ Name = 'the machine and logon server'; Text = 'LAPTOP-KITCHECK via DC-KITCHECK'; Forbidden = @('LAPTOP-KITCHECK', 'DC-KITCHECK') },
    @{ Name = 'an email address'; Text = 'mail jane.doe@contoso.example'; Forbidden = @('jane.doe', 'contoso') },
    @{ Name = 'a file name read as a domain'; Text = 'notes.md'; Forbidden = @('notes.md') },
    @{ Name = 'a domain under a file like suffix'; Text = 'files.contoso.zip and *.contoso.md'; Forbidden = @('contoso') },
    # Each case below is the only one that fails when one rule is removed:
    # the email pattern, the user name, a DNS domain label, the logon
    # domain, the profile path, underscore joins and 8.3 short names.
    @{ Name = 'an email address with no dot before the at'; Text = 'mail jsmith@contoso.example'; Forbidden = @('jsmith', 'contoso') },
    @{ Name = 'the user name outside a path'; Text = 'signed in as jdoe-kitcheck today'; Forbidden = @('jdoe-kitcheck') },
    @{ Name = 'a DNS domain label alone'; Text = 'the fabrikamkitcheck team'; Forbidden = @('fabrikamkitcheck') },
    @{ Name = 'the logon domain'; Text = 'account FABKITDOM\jdoe-kitcheck'; Forbidden = @('FABKITDOM', 'jdoe-kitcheck') },
    @{ Name = 'a user name joined by underscores'; Text = 'owner adm_jdoe-kitcheck and jdoe-kitcheck_adm'; Forbidden = @('jdoe-kitcheck') },
    @{ Name = 'a profile folder named apart from the user'; Text = 'C:\Users\jd-profkit\AppData\Local\x.json and c:\USERS\JD-PROFKIT\Desktop'; Forbidden = @('jd-profkit') },
    @{ Name = 'short 8.3 names'; Text = 'C:\Users\JDOE-K~1\AppData and C:\FABRIK~2\x'; Forbidden = @('JDOE-K', 'FABRIK') },
    # The window class exemption is for capitalised system class names
    # only: a host under the same labels, written as hosts are, is not one.
    @{ Name = 'a host named like a system window class'; Text = 'windows.ui.contoso.example and Windows.UI.Core.contoso.example'; Forbidden = @('contoso') }
)

# Values the redaction must leave exactly as they are.
$keptValues = @(
    'README.md',
    'chrome.exe',
    'S-1-1-0',
    'https://clients2.google.com/service/update2/crx',
    'com.microsoft.browsercore',
    'ControlType.TabItem',
    'http://localhost:8080/x',
    '<domain>',
    '<email address>',
    '<short name>',
    # System window classes: a Store application's core window and frame,
    # and other dotted classes Windows gives its own windows.
    'Windows.UI.Core.CoreWindow',
    'ApplicationFrameWindow',
    'Windows.UI.Input.InputSite.WindowClass',
    'Windows.UI.Composition.DesktopWindowContentBridge',
    'Microsoft.UI.Content.DesktopChildSiteBridge'
)

function Test-Survives {
    <# The forbidden strings found in a text, without case. #>
    param([string]$Text, [string[]]$Forbidden)
    $foundStrings = @()
    foreach ($forbiddenString in $Forbidden) {
        if ($Text.IndexOf($forbiddenString, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) { $foundStrings += $forbiddenString }
    }
    return , $foundStrings
}

$scratchFolderPath = Join-Path ([System.IO.Path]::GetTempPath()) ('tfii-kit-functions-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratchFolderPath | Out-Null
try {
    $identifyingValues = @(Get-IdentifyingValueList)
    $experimentSession = @{ ResultsFolderPath = $scratchFolderPath; Problems = @(); WrittenFileNames = @() }
    $caseNumber = 0
    foreach ($leakCase in $leakCases) {
        $caseNumber += 1
        $routeOutputs = [ordered]@{}
        $routeOutputs['value'] = [string](Protect-RecordedValue -RecordedValue $leakCase.Text -IdentifyingValues $identifyingValues -RemainingDepth $script:ProtectionDepthLimit)
        $keyedRecord = [ordered]@{}
        $keyedRecord[$leakCase.Text] = 1
        $protectedKeyed = Protect-RecordedValue -RecordedValue $keyedRecord -IdentifyingValues $identifyingValues -RemainingDepth $script:ProtectionDepthLimit
        $routeOutputs['key'] = (@($protectedKeyed.get_Keys()) -join ' ')
        $routeOutputs['external name'] = Protect-ExternalName -ExternalName $leakCase.Text
        $routeOutputs['whole text fallback'] = Protect-JsonTextWhole -JsonText (ConvertTo-Json -InputObject @{ caseValue = $leakCase.Text }) -IdentifyingValues $identifyingValues
        $resultFilePath = Write-ResultFile -ExperimentSession $experimentSession -FileName ('case-' + $caseNumber + '.json') -ResultObject ([ordered]@{ caseValue = $leakCase.Text })
        $routeOutputs['result file'] = [System.IO.File]::ReadAllText($resultFilePath)
        foreach ($routeName in @($routeOutputs.get_Keys())) {
            $survivors = Test-Survives -Text $routeOutputs[$routeName] -Forbidden $leakCase.Forbidden
            if ($survivors.Count -gt 0) {
                $failures += ($leakCase.Name + ' leaked ' + ($survivors -join ', ') + ' through the ' + $routeName + ': ' + $routeOutputs[$routeName])
            }
        }
    }
    foreach ($keptValue in $keptValues) {
        $protectedValue = [string](Protect-RecordedValue -RecordedValue $keptValue -IdentifyingValues $identifyingValues -RemainingDepth $script:ProtectionDepthLimit)
        if ($protectedValue -cne $keptValue) { $failures += ($keptValue + ' was changed to ' + $protectedValue) }
    }

    # Absolute paths outside the profile, in an external name or an error
    # message: their folders go, a file name with a known extension stays,
    # and a pipe name is not a network path.
    $pathCases = @(
        @{ Text = 'Cannot find path ''D:\Fabrikam Projects\ledger\tfiid.exe'' because it does not exist.'; Forbidden = @('Fabrikam', 'ledger'); Kept = @('<path>\tfiid.exe', 'because it does not exist') },
        @{ Text = 'Access to the path E:\Kitcheck Secret\notes is denied.'; Forbidden = @('Kitcheck Secret', 'notes'); Kept = @('<path> is denied.') },
        @{ Text = 'copy from \\fileserver\share\Fabrikam Plans\x.msi failed'; Forbidden = @('fileserver', 'share', 'Fabrikam'); Kept = @('<network path> failed') },
        @{ Text = 'the pipe \\.\pipe\tfii-kitcheck is busy'; Forbidden = @(); Kept = @('\\.\pipe\tfii-kitcheck is busy') }
    )
    foreach ($pathCase in $pathCases) {
        $protectedPath = Protect-ExternalName -ExternalName $pathCase.Text
        $survivors = Test-Survives -Text $protectedPath -Forbidden $pathCase.Forbidden
        if ($survivors.Count -gt 0) { $failures += ('a path leaked ' + ($survivors -join ', ') + ': ' + $protectedPath) }
        foreach ($keptPart in $pathCase.Kept) {
            if ($protectedPath.IndexOf($keptPart) -lt 0) { $failures += ('the path redaction lost ' + $keptPart + ': ' + $protectedPath) }
        }
    }

    # The title description: counts only, unless the text is asked for.
    $titleText = 'Inbox - jane ' + [char]0x200B + [char]0x4E2D
    $describedTitle = Get-TextDescription -Text $titleText
    if ($describedTitle.Contains('text')) { $failures += 'the title description kept the text without being asked' }
    # Read by index: length and text are keys here, not properties.
    if ($describedTitle['length'] -ne $titleText.Length) { $failures += ('the title description gave length ' + $describedTitle['length'] + ', not ' + $titleText.Length) }
    $describedJson = ConvertTo-Json -InputObject $describedTitle -Depth 4
    if ($describedJson.IndexOf('jane') -ge 0 -or $describedJson.IndexOf('Inbox') -ge 0) { $failures += 'the title description holds part of the title' }
    # The zero width space is a format character, so neither a space nor a
    # letter of a named script.
    $expectedCategories = [ordered]@{ 'Latin' = 9; 'space' = 3; 'punctuation or symbol' = 1; 'other letters or marks' = 1; 'CJK ideographs' = 1 }
    foreach ($categoryName in @($expectedCategories.get_Keys())) {
        $expectedCount = $expectedCategories[$categoryName]
        $countedValue = $describedTitle['characterCategories'][$categoryName]
        if ($countedValue -ne $expectedCount) { $failures += ('the title description counted ' + $countedValue + ' ' + $categoryName + ', not ' + $expectedCount) }
    }
    $keptTitle = Get-TextDescription -Text $titleText -IncludeText
    if ($keptTitle['text'] -cne $titleText) { $failures += 'the title description did not keep the text when asked' }
    $emptyTitle = Get-TextDescription -Text $null
    if ($emptyTitle['length'] -ne 0) { $failures += 'an absent title did not describe as length 0' }
}
finally {
    foreach ($variableName in @($savedEnvironment.Keys)) {
        [System.Environment]::SetEnvironmentVariable($variableName, $savedEnvironment[$variableName], 'Process')
    }
    Remove-Item -LiteralPath $scratchFolderPath -Recurse -Force
}

if ($failures.Count -gt 0) {
    foreach ($failure in $failures) { Write-Host ('FAILED: ' + $failure) }
    exit 1
}
Write-Host ('no leak in ' + $leakCases.Count + ' cases through 5 routes; ' + $keptValues.Count + ' kept values unchanged; the title description holds')
exit 0

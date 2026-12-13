<#
Experiment 15 of the tfii plan (docs/SPECIFICATION.md, section 17): the
managed work machine's policies that bear on tfii, recorded by reading them,
never by trying to get round them (WF21, WD20).

What it reads:
  - Windows version and edition, display languages, whether the machine is
    joined to a domain, whether the Entra ID join key exists and how many
    entries it has (never their values), and this session's integrity level
  - the PowerShell execution policy at every scope, the language mode, and
    the PowerShell policy keys
  - AppLocker's effective policy, the Application Identity service, Windows
    Defender Application Control and Device Guard status, Software
    Restriction Policies and Explorer's run restrictions
  - SmartScreen and Smart App Control settings
  - Edge, Chrome and Firefox policies under HKLM and HKCU Software\Policies
    (extension and native messaging lists, user level native messaging
    hosts, accessibility related policies), Firefox's policies.json, the
    native messaging hosts already registered (vendor names, others counted),
    and each browser's version; the author is asked for the policy count
    edge://policy and chrome://policy show, which includes cloud policies
  - Task Scheduler policies and service state
  - the security products Windows Security Center lists, Microsoft Defender's
    status and attack surface reduction rules where readable, and which
    common endpoint security services are present

What it changes: nothing. No policy, registry value, setting or browser
profile is written, and nothing tries to get round a restriction. It writes
only its own results file. Where a read is refused, the refusal is recorded
as a finding and the experiment carries on.

Two active tests are offered, each skipped unless the author answers yes:
  - whether an unsigned PowerShell script and an unsigned batch file, written
    into the results folder, run in a new process under the policy as it is
  - whether a scheduled task can be registered for the author's own account:
    one task, disabled, with no trigger and an action that would only open
    Notepad; it is never run and is removed at once

Names, machine names, domains, account identifiers, addresses and the user
profile path are replaced with placeholders in the results, and so is every
domain and message an organisation wrote into a policy.

Run it alone with .\Invoke-Experiment15Policies.ps1, or through
.\Invoke-WindowsExperiments.ps1.
#>
param([hashtable]$ExperimentSession)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path $PSScriptRoot 'ExperimentKitCommon.ps1')

$probeTaskName = 'tfii experiment 15 probe'
$childProcessWaitLimitSeconds = 30
# How deep a Firefox policy value is walked; Firefox's own policies nest
# three or four levels.
$policyValueDepthLimit = 12

# Executables a path rule may name that identify no organisation: the
# browsers, their updaters and helpers, and Windows programs that rules
# commonly allow or block. Any other file name in a rule keeps only its
# extension.
$knownExecutableNames = @(
    'chrome.exe', 'chrome_proxy.exe', 'chrome_pwa_launcher.exe', 'elevation_service.exe', 'notification_helper.exe', 'GoogleUpdate.exe', 'GoogleUpdater.exe', 'updater.exe',
    'msedge.exe', 'msedge_proxy.exe', 'msedge_pwa_launcher.exe', 'msedgewebview2.exe', 'MicrosoftEdgeUpdate.exe', 'identity_helper.exe', 'ie_to_edge_stub.exe', 'cookie_exporter.exe',
    'firefox.exe', 'maintenanceservice.exe', 'default-browser-agent.exe', 'pingsender.exe', 'plugin-container.exe', 'crashreporter.exe', 'private_browsing.exe',
    'cmd.exe', 'powershell.exe', 'powershell_ise.exe', 'pwsh.exe', 'mshta.exe', 'wscript.exe', 'cscript.exe', 'regsvr32.exe', 'rundll32.exe', 'msiexec.exe',
    'explorer.exe', 'notepad.exe', 'regedit.exe', 'reg.exe', 'schtasks.exe', 'taskmgr.exe', 'msbuild.exe', 'installutil.exe', 'regasm.exe', 'regsvcs.exe', 'cmstp.exe', 'bitsadmin.exe', 'certutil.exe', 'wmic.exe'
)


# Folder names in a path rule (AppLocker, Software Restriction Policies,
# Explorer's run lists) that name no organisation: Windows' own folders and
# the browsers' install folders. Any other folder name in a rule is replaced.
$genericPathSegments = @(
    '*', 'Users', 'Public', 'AppData', 'Local', 'LocalLow', 'Roaming', 'Temp', 'Program Files', 'Program Files (x86)', 'ProgramData',
    'Windows', 'System32', 'SysWOW64', 'Downloads', 'Desktop', 'Documents', 'Microsoft', 'WindowsApps', 'Programs',
    'Google', 'Chrome', 'Chrome Beta', 'Chrome Dev', 'Application', 'Mozilla Firefox', 'Mozilla', 'Firefox', 'Microsoft Edge', 'Edge', 'EdgeCore', 'EdgeUpdate', 'EdgeWebView'
)

# Browser policy names that bear on tfii: extensions, native messaging,
# accessibility and UI Automation, private windows and developer mode.
$relevantBrowserPolicyPattern = '(?i)Extension|NativeMessaging|Accessibility|UiAutomation|ScreenReader|InPrivate|Incognito|PrivateBrowsing|SmartScreen|DeveloperTools|DeveloperMode|Addon|Install'

$browserDefinitions = @(
    @{ Name = 'Edge'; PolicyKeyTail = 'Microsoft\Edge'; ExecutableName = 'msedge.exe'; NativeHostKeyTail = 'Microsoft\Edge\NativeMessagingHosts'; IsChromium = $true },
    @{ Name = 'Chrome'; PolicyKeyTail = 'Google\Chrome'; ExecutableName = 'chrome.exe'; NativeHostKeyTail = 'Google\Chrome\NativeMessagingHosts'; IsChromium = $true },
    @{ Name = 'Firefox'; PolicyKeyTail = 'Mozilla\Firefox'; ExecutableName = 'firefox.exe'; NativeHostKeyTail = 'Mozilla\NativeMessagingHosts'; IsChromium = $false }
)

# Service names of common endpoint security products, read from the service
# list only, so their presence can be told apart from Security Center's view.
$knownSecurityServices = [ordered]@{
    'WinDefend' = 'Microsoft Defender Antivirus'
    'Sense' = 'Microsoft Defender for Endpoint'
    'CSFalconService' = 'CrowdStrike Falcon'
    'SentinelAgent' = 'SentinelOne'
    'CbDefense' = 'Carbon Black Cloud'
    'CylanceSvc' = 'Cylance'
    'cyserver' = 'Palo Alto Cortex XDR'
    'xagt' = 'Trellix Endpoint Security (FireEye)'
    'masvc' = 'Trellix Agent (McAfee)'
    'SepMasterService' = 'Symantec Endpoint Protection'
    'ekrn' = 'ESET'
    'Sophos MCS Agent' = 'Sophos'
    'TmCCSF' = 'Trend Micro'
    'TaniumClient' = 'Tanium'
    'ZSAService' = 'Zscaler Client Connector'
    'elastic-endpoint' = 'Elastic Endpoint'
}

function Get-OperatingSystemFacts {
    param([hashtable]$Experiment)
    $operatingSystem = Get-CimInstance -OperationTimeoutSec $script:CimOperationTimeoutSeconds -ClassName Win32_OperatingSystem
    $computerSystem = Get-CimInstance -OperationTimeoutSec $script:CimOperationTimeoutSeconds -ClassName Win32_ComputerSystem
    $currentVersion = Get-RegistryKeyRecord -Experiment $Experiment -KeyPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion' -ValueNamePattern '^(EditionID|DisplayVersion|ReleaseId|CurrentBuild|UBR|InstallationType|ProductName)$'
    return [ordered]@{
        caption = $operatingSystem.Caption
        version = $operatingSystem.Version
        buildNumber = $operatingSystem.BuildNumber
        architecture = $operatingSystem.OSArchitecture
        currentVersionValues = $currentVersion
        userInterfaceCulture = (Get-UICulture).Name
        formatCulture = (Get-Culture).Name
        partOfDomain = $computerSystem.PartOfDomain
        domainRole = $computerSystem.DomainRole
    }
}

function Get-DeviceJoinFacts {
    <# Whether the machine is joined to Entra ID, or registered as a
       workplace device, from the registry: only whether the keys exist and
       how many join entries there are. The entries' values, which name the
       tenant and the user, are not read. #>
    $joinInfoPath = 'HKLM:\SYSTEM\CurrentControlSet\Control\CloudDomainJoin\JoinInfo'
    $joinFacts = [ordered]@{
        entraJoinKeyPresent = (Test-Path -LiteralPath $joinInfoPath)
        entraJoinEntryCount = 0
        # A registered (workplace joined) device keeps its state under this
        # key; only whether the key exists is recorded.
        workplaceJoinKeyPresent = (Test-Path -LiteralPath 'HKCU:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\WorkplaceJoin')
    }
    if ($joinFacts.entraJoinKeyPresent) {
        $joinFacts.entraJoinEntryCount = @(Get-ChildItem -LiteralPath $joinInfoPath).Count
    }
    return $joinFacts
}

function Get-SessionIntegrityFacts {
    <# Reads this session's groups by their well known identifiers only, so
       no group or account name is recorded. #>
    $whoamiPath = Join-Path $env:SystemRoot 'System32\whoami.exe'
    $groupLines = @(& $whoamiPath /groups /fo csv /nh)
    $groupRows = @($groupLines | ConvertFrom-Csv -Header 'GroupName', 'GroupType', 'Sid', 'Attributes')
    $integrityNames = @{
        'S-1-16-4096' = 'low'
        'S-1-16-8192' = 'medium'
        'S-1-16-8448' = 'medium plus'
        'S-1-16-12288' = 'high (elevated)'
        'S-1-16-16384' = 'system'
    }
    $integrityFacts = [ordered]@{
        whoamiExitCode = $LASTEXITCODE
        integrityLevel = 'not found'
        administratorsGroupPresent = $false
        administratorsGroupAttributes = $null
    }
    foreach ($groupRow in $groupRows) {
        if ($integrityNames.ContainsKey($groupRow.Sid)) {
            $integrityFacts.integrityLevel = $integrityNames[$groupRow.Sid]
        }
        if ($groupRow.Sid -eq 'S-1-5-32-544') {
            $integrityFacts.administratorsGroupPresent = $true
            $integrityFacts.administratorsGroupAttributes = $groupRow.Attributes
        }
    }
    return $integrityFacts
}

function Get-CurrentUserSid {
    <# This account's identifier, which AppLocker resolves where a name such
       as AzureAD\name may not resolve. Read in process; whoami is used only
       where the language mode refuses that, and the fallback is recorded.
       Results replace the identifier with a placeholder. #>
    param([hashtable]$Experiment)
    try {
        return [string][Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    }
    catch {
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName 'read this account''s SID in process; whoami is used instead' -CaughtError $caughtError
        $whoamiPath = Join-Path $env:SystemRoot 'System32\whoami.exe'
        $userRow = @(& $whoamiPath /user /fo csv /nh) | ConvertFrom-Csv -Header 'UserName', 'Sid' | Select-Object -First 1
        return [string]$userRow.Sid
    }
}

function Get-PowerShellFacts {
    param([hashtable]$Experiment)
    $scopedPolicies = @()
    foreach ($scopedPolicy in @(Get-ExecutionPolicy -List)) {
        $scopedPolicies += [ordered]@{ scope = [string]$scopedPolicy.Scope; policy = [string]$scopedPolicy.ExecutionPolicy }
    }
    $lockdownVariable = $null
    if (Test-Path -LiteralPath 'Env:__PSLockdownPolicy') {
        $lockdownVariable = (Get-Item -LiteralPath 'Env:__PSLockdownPolicy').Value
    }
    return [ordered]@{
        executionPolicyByScope = $scopedPolicies
        effectiveExecutionPolicy = [string](Get-ExecutionPolicy)
        languageMode = [string]$ExecutionContext.SessionState.LanguageMode
        powerShellVersion = [string]$PSVersionTable.PSVersion
        lockdownPolicyEnvironmentVariable = $lockdownVariable
        machinePolicyKey = Get-RegistryKeyRecord -Experiment $Experiment -KeyPath 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\PowerShell' -SubkeyNamePattern '.*'
        userPolicyKey = Get-RegistryKeyRecord -Experiment $Experiment -KeyPath 'HKCU:\SOFTWARE\Policies\Microsoft\Windows\PowerShell' -SubkeyNamePattern '.*'
        kitFilesMarkOfTheWeb = Get-KitFileZoneFacts -Experiment $Experiment
    }
}

function Get-KitFileZoneFacts {
    <# Whether the kit's own files carry the mark of the web, which a
       RemoteSigned policy refuses unsigned. Only the zone number is kept; the
       mark's other lines can hold the address the file came from. #>
    param([hashtable]$Experiment)
    $zoneFacts = @()
    foreach ($kitFile in @(Get-ChildItem -LiteralPath $PSScriptRoot -File)) {
        $zoneFact = [ordered]@{ file = $kitFile.Name; zoneIdentifierPresent = $false; zoneId = $null }
        try {
            foreach ($fileStream in @(Get-Item -LiteralPath $kitFile.FullName -Stream '*')) {
                if ($fileStream.Stream -eq 'Zone.Identifier') {
                    $zoneFact.zoneIdentifierPresent = $true
                    foreach ($zoneLine in @(Get-Content -LiteralPath $kitFile.FullName -Stream 'Zone.Identifier')) {
                        if ($zoneLine -match '^ZoneId=(\d+)') { $zoneFact.zoneId = [int]$Matches[1] }
                    }
                }
            }
        }
        catch {
            $caughtError = $_
            Add-ExperimentProblem -Experiment $Experiment -StepName ('read the file streams of ' + $kitFile.Name) -CaughtError $caughtError
            $zoneFact.readFailed = $true
        }
        $zoneFacts += $zoneFact
    }
    return , $zoneFacts
}

function Get-AppLockerFacts {
    param([hashtable]$Experiment)
    $appLockerFacts = [ordered]@{}
    $appLockerFacts.applicationIdentityService = Invoke-RecordedStep -Experiment $Experiment -StepName 'Application Identity service' -StepScript { Get-ServiceFacts -ServiceName 'AppIDSvc' }
    try {
        Get-Command -Name 'Get-AppLockerPolicy' -ErrorAction Stop | Out-Null
        $appLockerFacts.moduleAvailable = $true
    }
    catch {
        $caughtError = $_
        $appLockerFacts.moduleAvailable = $false
        $appLockerFacts.moduleUnavailableReason = Protect-ExternalName -ExternalName $caughtError.Exception.Message
        return $appLockerFacts
    }
    $policyXmlText = $null
    try {
        $policyXmlText = [string](Get-AppLockerPolicy -Effective -Xml)
    }
    catch {
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName 'read the effective AppLocker policy' -CaughtError $caughtError
        $appLockerFacts.effectivePolicy = 'could not be read'
        return $appLockerFacts
    }
    $appLockerFacts.scriptCollectionEnforcementMode = Get-CollectionEnforcementMode -PolicyXmlText $policyXmlText -CollectionType 'Script'
    $appLockerFacts.exeCollectionEnforcementMode = Get-CollectionEnforcementMode -PolicyXmlText $policyXmlText -CollectionType 'Exe'
    try {
        $policyDocument = [xml]$policyXmlText
        $ruleCollections = @()
        foreach ($ruleCollection in @($policyDocument.SelectNodes('/AppLockerPolicy/RuleCollection'))) {
            $collectionFacts = [ordered]@{
                type = $ruleCollection.GetAttribute('Type')
                enforcementMode = $ruleCollection.GetAttribute('EnforcementMode')
                rules = @()
            }
            foreach ($ruleElement in @($ruleCollection.SelectNodes('*'))) {
                $collectionFacts.rules += Get-AppLockerRuleFacts -RuleElement $ruleElement
            }
            $ruleCollections += $collectionFacts
        }
        $appLockerFacts.ruleCollections = $ruleCollections
    }
    catch {
        # ConstrainedLanguage mode can refuse the XML calls. Then only each
        # collection's type, mode and rule count is kept from the text.
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName 'read the AppLocker policy as XML; collection modes kept from the text instead' -CaughtError $caughtError
        $collectionSummaries = @()
        foreach ($collectionType in @('Exe', 'Msi', 'Script', 'Dll', 'Appx')) {
            $collectionSummaries += [ordered]@{ type = $collectionType; enforcementMode = (Get-CollectionEnforcementMode -PolicyXmlText $policyXmlText -CollectionType $collectionType) }
        }
        $appLockerFacts.ruleCollectionModes = $collectionSummaries
    }
    $appLockerFacts.kitScriptsDecision = Invoke-RecordedStep -Experiment $Experiment -StepName 'AppLocker decision for the kit''s scripts' -StepScript { Get-AppLockerDecisionsForKitScripts -Experiment $Experiment }
    return $appLockerFacts
}

function Get-CollectionEnforcementMode {
    <# A collection's mode, read from the policy text, so it is known even
       where the XML cannot be parsed. Not configured or audit only means the
       collection blocks nothing, whatever a test says. #>
    param([string]$PolicyXmlText, [string]$CollectionType)
    if ($PolicyXmlText -match ('<RuleCollection\b[^>]*\bType="' + $CollectionType + '"[^>]*>')) {
        $collectionTag = $Matches[0]
        if ($collectionTag -match 'EnforcementMode="(\w+)"') { return $Matches[1] }
        return 'NotConfigured (no mode given)'
    }
    return 'no such collection'
}

function Protect-RulePath {
    <# Keeps drive letters, path variables, wildcards, Windows' and the
       browsers' own folder names, and a final file name that is a known
       browser or Windows executable, so a rule allowing chrome.exe or
       %OSDRIVE%\Users\*\AppData still reads as such. Any other folder name
       can name the organisation and is replaced; any other file name keeps
       only its extension. #>
    param([string]$RulePath)
    # A Software Restriction Policy rule can name a registry value holding a
    # path, written %HKEY_...%; under SOFTWARE\Microsoft it is Windows' own,
    # so it is kept up to and including its closing percent sign. Whatever
    # follows is an ordinary path and is redacted folder by folder. Under App
    # Paths or Uninstall the key names a product, which may be the
    # organisation's, so such a value is redacted folder by folder whole.
    $keptRegistryPrefix = ''
    $remainingPath = $RulePath
    if ($RulePath -match '(?i)^(%HKEY_[A-Z_]+\\SOFTWARE\\Microsoft\\[^%]*%)(.*)$' -and $Matches[1] -notmatch '(?i)\\(App Paths|Uninstall)\\') {
        $keptRegistryPrefix = $Matches[1]
        $remainingPath = $Matches[2]
        if ($remainingPath -eq '') { return $keptRegistryPrefix }
    }
    $pathSegments = $remainingPath.Split('\')
    $protectedSegments = @()
    for ($segmentIndex = 0; $segmentIndex -lt $pathSegments.Length; $segmentIndex++) {
        $pathSegment = $pathSegments[$segmentIndex]
        $isFinalSegment = $segmentIndex -eq $pathSegments.Length - 1
        if ($pathSegment -eq '' -or $pathSegment -match '^[A-Za-z]:$' -or $pathSegment -match '^%[A-Za-z0-9_]+%$' -or $pathSegment -match '^\*(\.[A-Za-z0-9]+)?$' -or $genericPathSegments -contains $pathSegment -or ($isFinalSegment -and $knownExecutableNames -contains $pathSegment)) {
            $protectedSegments += $pathSegment
        }
        elseif ($isFinalSegment -and $pathSegment -match '^[^*?<>]+(\.[A-Za-z0-9]{1,8})$') {
            # Another file name can name the organisation; its extension
            # still says what kind of file the rule is about.
            $protectedSegments += ('<name>' + $Matches[1])
        }
        else {
            $protectedSegments += '<name>'
        }
    }
    return ($keptRegistryPrefix + ($protectedSegments -join '\'))
}

function Protect-RulePathsInRecord {
    <# Applies Protect-RulePath to the path values of a registry record and
       its subkeys, and drops free text values such as a rule's description. #>
    param($KeyRecord, [string]$PathValueNamePattern, [string]$FreeTextValueNamePattern)
    if ($null -ne $KeyRecord['values']) {
        $protectedValues = [ordered]@{}
        foreach ($valueName in @($KeyRecord['values'].get_Keys())) {
            $recordedValue = $KeyRecord['values'][$valueName]
            if ($FreeTextValueNamePattern -and $valueName -match $FreeTextValueNamePattern) {
                $protectedValues[$valueName] = '<free text removed>'
            }
            elseif ($valueName -match $PathValueNamePattern -and $recordedValue -is [string]) {
                $protectedValues[$valueName] = Protect-RulePath -RulePath $recordedValue
            }
            else {
                $protectedValues[$valueName] = $recordedValue
            }
        }
        $KeyRecord['values'] = $protectedValues
    }
    if ($null -ne $KeyRecord['subkeys']) {
        foreach ($subkeyRecord in @($KeyRecord['subkeys'])) {
            Protect-RulePathsInRecord -KeyRecord $subkeyRecord -PathValueNamePattern $PathValueNamePattern -FreeTextValueNamePattern $FreeTextValueNamePattern | Out-Null
        }
    }
    return $KeyRecord
}

function Get-AppLockerRuleFacts {
    <# A rule's name and description are left out: they are free text the
       organisation wrote. A publisher other than the browser and system
       vendors is replaced, since it can name the organisation. #>
    param($RuleElement)
    $ruleFacts = [ordered]@{
        kind = $RuleElement.LocalName
        action = $RuleElement.GetAttribute('Action')
        userOrGroupSid = $RuleElement.GetAttribute('UserOrGroupSid')
        pathConditions = @()
        publisherConditions = @()
        hashConditionCount = 0
        exceptionCount = @($RuleElement.SelectNodes('Exceptions/*')).Count
    }
    foreach ($pathCondition in @($RuleElement.SelectNodes('Conditions/FilePathCondition'))) {
        $ruleFacts.pathConditions += (Protect-RulePath -RulePath $pathCondition.GetAttribute('Path'))
    }
    foreach ($publisherCondition in @($RuleElement.SelectNodes('Conditions/FilePublisherCondition'))) {
        $publisherName = $publisherCondition.GetAttribute('PublisherName')
        $productName = $publisherCondition.GetAttribute('ProductName')
        $binaryName = $publisherCondition.GetAttribute('BinaryName')
        # Another publisher's product and file names can name the
        # organisation as well as the publisher can.
        if ($publisherName -ne '*' -and $publisherName -notmatch '(?i)MICROSOFT|GOOGLE|MOZILLA') {
            $publisherName = '<another publisher>'
            if ($productName -ne '*') { $productName = '<another product>' }
            if ($binaryName -ne '*') { $binaryName = '<another file>' }
        }
        $ruleFacts.publisherConditions += [ordered]@{
            publisherName = $publisherName
            productName = $productName
            binaryName = $binaryName
        }
    }
    $ruleFacts.hashConditionCount = @($RuleElement.SelectNodes('Conditions/FileHashCondition/FileHash')).Count
    return $ruleFacts
}

function Get-AppLockerDecisionsForKitScripts {
    <# Asks AppLocker what it would decide for this kit's own unsigned scripts
       and this user. This evaluates the policy; it runs nothing. #>
    param([hashtable]$Experiment)
    $effectivePolicy = Get-AppLockerPolicy -Effective
    $currentUserSid = Get-CurrentUserSid -Experiment $Experiment
    $decisions = @()
    foreach ($kitScript in @(Get-ChildItem -LiteralPath $PSScriptRoot -Filter '*.ps1' -File)) {
        try {
            $testResult = Test-AppLockerPolicy -PolicyObject $effectivePolicy -Path $kitScript.FullName -User $currentUserSid
            $decisions += [ordered]@{ file = $kitScript.Name; policyDecision = [string]$testResult.PolicyDecision; note = 'read beside scriptCollectionEnforcementMode: a collection not configured or in audit only blocks nothing' }
        }
        catch {
            $caughtError = $_
            Add-ExperimentProblem -Experiment $Experiment -StepName ('ask AppLocker about ' + $kitScript.Name) -CaughtError $caughtError
            $decisions += [ordered]@{ file = $kitScript.Name; policyDecision = 'could not be evaluated' }
        }
    }
    return , $decisions
}

function Get-ServiceFacts {
    param([string]$ServiceName)
    foreach ($foundService in @(Get-Service)) {
        if ($foundService.Name -eq $ServiceName) {
            return [ordered]@{ present = $true; status = [string]$foundService.Status; startType = [string](Get-PropertyIfPresent -SourceObject $foundService -PropertyName 'StartType') }
        }
    }
    return [ordered]@{ present = $false }
}

function ConvertTo-EnforcementName {
    <# Win32_DeviceGuard reports enforcement as 0, 1 or 2; any other value,
       or none, is kept as it was read. #>
    param($EnforcementValue)
    $enforcementNames = @{ 0 = 'off'; 1 = 'audit mode'; 2 = 'enforced' }
    if ($EnforcementValue -is [int] -or $EnforcementValue -is [uint32]) {
        if ($enforcementNames.ContainsKey([int]$EnforcementValue)) { return $enforcementNames[[int]$EnforcementValue] }
    }
    return $EnforcementValue
}

function Get-DeviceGuardFacts {
    $deviceGuard = Get-CimInstance -OperationTimeoutSec $script:CimOperationTimeoutSeconds -Namespace 'root\Microsoft\Windows\DeviceGuard' -ClassName 'Win32_DeviceGuard'
    return [ordered]@{
        codeIntegrityPolicyEnforcement = ConvertTo-EnforcementName (Get-PropertyIfPresent -SourceObject $deviceGuard -PropertyName 'CodeIntegrityPolicyEnforcementStatus')
        userModeCodeIntegrityPolicyEnforcement = ConvertTo-EnforcementName (Get-PropertyIfPresent -SourceObject $deviceGuard -PropertyName 'UsermodeCodeIntegrityPolicyEnforcementStatus')
        virtualizationBasedSecurityStatus = Get-PropertyIfPresent -SourceObject $deviceGuard -PropertyName 'VirtualizationBasedSecurityStatus'
        securityServicesConfigured = Get-PropertyIfPresent -SourceObject $deviceGuard -PropertyName 'SecurityServicesConfigured'
        securityServicesRunning = Get-PropertyIfPresent -SourceObject $deviceGuard -PropertyName 'SecurityServicesRunning'
    }
}

function Get-CodeIntegrityFacts {
    param([hashtable]$Experiment)
    $codeIntegrityFacts = [ordered]@{}
    $codeIntegrityFacts.deviceGuard = Invoke-RecordedStep -Experiment $Experiment -StepName 'Device Guard status' -StepScript { Get-DeviceGuardFacts }
    $codeIntegrityFolder = Join-Path $env:SystemRoot 'System32\CodeIntegrity'
    $codeIntegrityFacts.singlePolicyFilePresent = Test-Path -LiteralPath (Join-Path $codeIntegrityFolder 'SiPolicy.p7b')
    try {
        $codeIntegrityFacts.activePolicyFileCount = @(Get-ChildItem -LiteralPath (Join-Path $codeIntegrityFolder 'CiPolicies\Active') -File).Count
    }
    catch {
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName 'count the active code integrity policy files' -CaughtError $caughtError
        $codeIntegrityFacts.activePolicyFileCount = 'could not be read'
    }
    return $codeIntegrityFacts
}

function Get-ExecutionRestrictionFacts {
    param([hashtable]$Experiment)
    return [ordered]@{
        # A Software Restriction Policy path rule keeps its path in ItemData;
        # its description is free text the organisation wrote.
        softwareRestrictionPolicies = Protect-RulePathsInRecord -PathValueNamePattern '^ItemData$' -FreeTextValueNamePattern '^(Description|FriendlyName)$' -KeyRecord (Get-RegistryKeyRecord -Experiment $Experiment -KeyPath 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\Safer\CodeIdentifiers' -SubkeyNamePattern '.*')
        userSoftwareRestrictionPolicies = Protect-RulePathsInRecord -PathValueNamePattern '^ItemData$' -FreeTextValueNamePattern '^(Description|FriendlyName)$' -KeyRecord (Get-RegistryKeyRecord -Experiment $Experiment -KeyPath 'HKCU:\SOFTWARE\Policies\Microsoft\Windows\Safer\CodeIdentifiers' -SubkeyNamePattern '.*')
        # Every text value of the DisallowRun and RestrictRun lists is a program name.
        machineExplorerRunRestrictions = Protect-RulePathsInRecord -PathValueNamePattern '.*' -KeyRecord (Get-RegistryKeyRecord -Experiment $Experiment -KeyPath 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer' -ValueNamePattern '(?i)Run' -SubkeyNamePattern '(?i)^(DisallowRun|RestrictRun)$')
        userExplorerRunRestrictions = Protect-RulePathsInRecord -PathValueNamePattern '.*' -KeyRecord (Get-RegistryKeyRecord -Experiment $Experiment -KeyPath 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer' -ValueNamePattern '(?i)Run' -SubkeyNamePattern '(?i)^(DisallowRun|RestrictRun)$')
    }
}

function Get-SmartScreenFacts {
    param([hashtable]$Experiment)
    return [ordered]@{
        windowsSystemPolicy = Get-RegistryKeyRecord -Experiment $Experiment -KeyPath 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\System' -ValueNamePattern '(?i)SmartScreen'
        defenderSmartScreenPolicy = Get-RegistryKeyRecord -Experiment $Experiment -KeyPath 'HKLM:\SOFTWARE\Policies\Microsoft\Windows Defender\SmartScreen'
        explorerSetting = Get-RegistryKeyRecord -Experiment $Experiment -KeyPath 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer' -ValueNamePattern '(?i)^(SmartScreenEnabled|AicEnabled)$'
        userAppHostSetting = Get-RegistryKeyRecord -Experiment $Experiment -KeyPath 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppHost' -ValueNamePattern '(?i)WebContentEvaluation|PreventOverride'
        smartAppControl = Get-RegistryKeyRecord -Experiment $Experiment -KeyPath 'HKLM:\SYSTEM\CurrentControlSet\Control\CI\Policy' -ValueNamePattern '(?i)VerifiedAndReputable'
    }
}

function Get-BrowserFacts {
    param([hashtable]$Experiment, [hashtable]$BrowserDefinition)
    $browserFacts = [ordered]@{}
    $browserFacts.installation = Invoke-RecordedStep -Experiment $Experiment -StepName ($BrowserDefinition.Name + ' installation and version') -StepScript { Get-BrowserInstallationFacts -Experiment $Experiment -BrowserDefinition $BrowserDefinition }
    $policyRecords = @()
    foreach ($hiveName in @('HKLM', 'HKCU')) {
        $policyRecords += Get-RegistryKeyRecord -Experiment $Experiment -KeyPath ($hiveName + ':\SOFTWARE\Policies\' + $BrowserDefinition.PolicyKeyTail) -ValueNamePattern $relevantBrowserPolicyPattern -SubkeyNamePattern $relevantBrowserPolicyPattern
    }
    $browserFacts.policies = $policyRecords
    $browserFacts.policySummary = Get-BrowserPolicySummary -PolicyRecords $policyRecords
    $registeredHosts = @()
    foreach ($hiveName in @('HKLM', 'HKCU')) {
        $hostKeyPath = $hiveName + ':\SOFTWARE\' + $BrowserDefinition.NativeHostKeyTail
        $hostFacts = [ordered]@{ hive = $hiveName; keyExists = (Test-Path -LiteralPath $hostKeyPath); vendorHostNames = @(); otherHostCount = 0 }
        if ($hostFacts.keyExists) {
            foreach ($hostKey in @(Get-ChildItem -LiteralPath $hostKeyPath)) {
                # An in house host is named after the organisation's domain,
                # so only vendor hosts are named and the rest counted.
                if (Test-VendorIdentifier -Identifier $hostKey.PSChildName) { $hostFacts.vendorHostNames += $hostKey.PSChildName } else { $hostFacts.otherHostCount += 1 }
            }
        }
        $registeredHosts += $hostFacts
    }
    $browserFacts.registeredNativeMessagingHosts = $registeredHosts
    if (-not $BrowserDefinition.IsChromium) {
        $browserFacts.policiesJson = Invoke-RecordedStep -Experiment $Experiment -StepName 'Firefox policies.json' -StepScript { Get-FirefoxPoliciesFileFacts -BrowserDefinition $BrowserDefinition }
    }
    return $browserFacts
}

function Find-BrowserExecutable {
    <# The browser's real executable path and the hive that registers it,
       from App Paths. The path is for reading files beside the executable
       and is never recorded as it is. #>
    param([hashtable]$BrowserDefinition)
    foreach ($hiveName in @('HKLM', 'HKCU')) {
        $appPathKey = $hiveName + ':\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\' + $BrowserDefinition.ExecutableName
        if (Test-Path -LiteralPath $appPathKey) {
            $appPathValues = Get-ItemProperty -LiteralPath $appPathKey
            $executablePath = $null
            if (Test-MemberPresent -SourceObject $appPathValues -MemberName '(default)') {
                # The stored path may be quoted.
                $executablePath = ([string]$appPathValues.'(default)').Trim().Trim('"')
            }
            if ($executablePath -and (Test-Path -LiteralPath $executablePath)) {
                return [ordered]@{ hiveName = $hiveName; executablePath = $executablePath }
            }
        }
    }
    return $null
}

function Get-BrowserInstallationFacts {
    param([hashtable]$Experiment, [hashtable]$BrowserDefinition)
    $foundExecutable = Find-BrowserExecutable -BrowserDefinition $BrowserDefinition
    if ($null -eq $foundExecutable) { return [ordered]@{ installed = $false } }
    $executableFile = Get-Item -LiteralPath $foundExecutable.executablePath
    return [ordered]@{
        installed = $true
        registeredIn = $foundExecutable.hiveName
        installedPerUser = ($foundExecutable.hiveName -eq 'HKCU')
        # An install outside the standard folders can name the organisation
        # in its folder names, so only a redacted copy is recorded.
        executablePath = Protect-RulePath -RulePath $foundExecutable.executablePath
        productVersion = $executableFile.VersionInfo.ProductVersion
    }
}

function Get-FirefoxPoliciesFileFacts {
    <# Firefox also reads policies from distribution\policies.json beside its
       executable. Only the policies that bear on tfii are kept. #>
    param([hashtable]$BrowserDefinition)
    $policiesFileSizeLimitBytes = 1048576
    # The real path, found again and never recorded; the installation facts
    # hold only a redacted copy.
    $foundExecutable = Find-BrowserExecutable -BrowserDefinition $BrowserDefinition
    if ($null -eq $foundExecutable) { return [ordered]@{ checked = $false; reason = 'Firefox is not installed' } }
    $policiesFilePath = Join-Path (Split-Path -Parent $foundExecutable.executablePath) 'distribution\policies.json'
    if (-not (Test-Path -LiteralPath $policiesFilePath)) { return [ordered]@{ checked = $true; present = $false } }
    $policiesFile = Get-Item -LiteralPath $policiesFilePath
    if ($policiesFile.Length -gt $policiesFileSizeLimitBytes) {
        return [ordered]@{ checked = $true; present = $true; read = $false; reason = 'larger than the ' + $policiesFileSizeLimitBytes + ' byte limit'; lengthBytes = $policiesFile.Length }
    }
    $policiesDocument = Get-Content -LiteralPath $policiesFilePath -Raw | ConvertFrom-Json
    $policyNames = @()
    $relevantPolicies = [ordered]@{}
    if (Test-MemberPresent -SourceObject $policiesDocument -MemberName 'policies') {
        foreach ($policyMember in @(Get-Member -InputObject $policiesDocument.policies -MemberType NoteProperty)) {
            $policyNames += (Protect-ExternalName -ExternalName $policyMember.Name)
            if ($policyMember.Name -match $relevantBrowserPolicyPattern) {
                # Kept as parsed values, so each string is redacted as it
                # is, with no JSON escaping to hide a path from the patterns.
                Add-ProtectedDictionaryEntry -Dictionary $relevantPolicies -ExternalName $policyMember.Name -EntryValue (ConvertTo-ProtectedPolicyValue -PolicyValue $policiesDocument.policies.($policyMember.Name) -RemainingDepth $policyValueDepthLimit)
            }
        }
    }
    return [ordered]@{ checked = $true; present = $true; read = $true; policyNames = $policyNames; relevantPolicies = $relevantPolicies }
}

function ConvertTo-ProtectedPolicyValue {
    <# Turns a value parsed from policies.json into dictionaries, arrays and
       scalars, putting every string through Protect-ExternalText and every
       message field to a placeholder, within a depth bound. #>
    param($PolicyValue, [int]$RemainingDepth)
    if ($null -eq $PolicyValue) { return $null }
    if ($RemainingDepth -le 0) { return '<deeper values left out>' }
    if ($PolicyValue -is [string]) { return Protect-ExternalText -Text $PolicyValue }
    if ($PolicyValue -is [System.Array]) {
        $protectedElements = @()
        foreach ($policyElement in $PolicyValue) {
            $protectedElements += , (ConvertTo-ProtectedPolicyValue -PolicyValue $policyElement -RemainingDepth ($RemainingDepth - 1))
        }
        return , $protectedElements
    }
    $noteMembers = @(Get-Member -InputObject $PolicyValue -MemberType NoteProperty)
    if ($noteMembers.Count -eq 0) { return $PolicyValue }
    $protectedObject = [ordered]@{}
    foreach ($noteMember in $noteMembers) {
        # Member names can be add-on IDs such as name@org.example, so they
        # are redacted as values are.
        if ($noteMember.Name -match '(?i)message') {
            Add-ProtectedDictionaryEntry -Dictionary $protectedObject -ExternalName $noteMember.Name -EntryValue '<message removed>'
        }
        else {
            Add-ProtectedDictionaryEntry -Dictionary $protectedObject -ExternalName $noteMember.Name -EntryValue (ConvertTo-ProtectedPolicyValue -PolicyValue $PolicyValue.($noteMember.Name) -RemainingDepth ($RemainingDepth - 1))
        }
    }
    return $protectedObject
}

function Get-BrowserPolicySummary {
    <# The answers the plan needs, drawn from the policies read above: can an
       extension from outside the store be installed, and can a native
       messaging host registered per user be used. #>
    param([object[]]$PolicyRecords)
    $policySummary = [ordered]@{
        extensionBlocklistBlocksAll = $false
        extensionSettingsBlockAllByDefault = $false
        extensionAllowlistEntryCount = 0
        extensionForcelistEntryCount = 0
        nativeMessagingBlocklistBlocksAll = $false
        nativeMessagingAllowlistEntryCount = 0
        nativeMessagingUserLevelHosts = 'not set'
        policyKeysPresent = @()
    }
    foreach ($policyRecord in $PolicyRecords) {
        if (-not $policyRecord.exists) { continue }
        $policySummary.policyKeysPresent += $policyRecord.path
        if ($null -ne $policyRecord['values']) {
            foreach ($valueName in @($policyRecord['values'].get_Keys())) {
                $policyValue = $policyRecord['values'][$valueName]
                if ($valueName -eq 'NativeMessagingUserLevelHosts') { $policySummary.nativeMessagingUserLevelHosts = $policyValue }
                if ($valueName -eq 'ExtensionSettings' -and [string]$policyValue -match '"\*"\s*:\s*\{[^}]*"installation_mode"\s*:\s*"blocked"') {
                    $policySummary.extensionSettingsBlockAllByDefault = $true
                }
            }
        }
        if ($null -eq $policyRecord['subkeys']) { continue }
        foreach ($subkeyRecord in @($policyRecord.subkeys)) {
            $subkeyName = Split-Path -Leaf $subkeyRecord.path
            $listEntries = @()
            if ($null -ne $subkeyRecord['values']) { $listEntries = @($subkeyRecord['values'].get_Values()) }
            $blocksAll = $listEntries -contains '*'
            switch -Regex ($subkeyName) {
                '^ExtensionInstall(Blocklist|Blacklist)$' { if ($blocksAll) { $policySummary.extensionBlocklistBlocksAll = $true } }
                '^ExtensionInstall(Allowlist|Whitelist)$' { $policySummary.extensionAllowlistEntryCount += $listEntries.Count }
                '^ExtensionInstallForcelist$' { $policySummary.extensionForcelistEntryCount += $listEntries.Count }
                '^NativeMessaging(Blocklist|Blacklist)$' { if ($blocksAll) { $policySummary.nativeMessagingBlocklistBlocksAll = $true } }
                '^NativeMessaging(Allowlist|Whitelist)$' { $policySummary.nativeMessagingAllowlistEntryCount += $listEntries.Count }
            }
        }
    }
    return $policySummary
}

function Get-TaskSchedulerFacts {
    param([hashtable]$Experiment)
    $visibleTaskCount = 'could not be read'
    try {
        $visibleTaskCount = @(Get-ScheduledTask).Count
    }
    catch {
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName 'count the scheduled tasks this account can see' -CaughtError $caughtError
    }
    return [ordered]@{
        scheduleService = Get-ServiceFacts -ServiceName 'Schedule'
        machinePolicy = Get-RegistryKeyRecord -Experiment $Experiment -KeyPath 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\Task Scheduler5.0'
        userPolicy = Get-RegistryKeyRecord -Experiment $Experiment -KeyPath 'HKCU:\SOFTWARE\Policies\Microsoft\Windows\Task Scheduler5.0'
        visibleTaskCount = $visibleTaskCount
    }
}

function ConvertFrom-ProductState {
    <# Security Center's productState packs the real time scanner state and
       the signature state into its second and third bytes. #>
    param([int]$ProductState)
    $stateHex = '{0:X6}' -f $ProductState
    $scannerByte = $stateHex.Substring(2, 2)
    $signatureByte = $stateHex.Substring(4, 2)
    $scannerStates = @{ '10' = 'on'; '11' = 'on'; '00' = 'off'; '01' = 'snoozed' }
    $signatureStates = @{ '00' = 'up to date'; '10' = 'out of date' }
    $scannerState = 'unknown (' + $scannerByte + ')'
    if ($scannerStates.ContainsKey($scannerByte)) { $scannerState = $scannerStates[$scannerByte] }
    $signatureState = 'unknown (' + $signatureByte + ')'
    if ($signatureStates.ContainsKey($signatureByte)) { $signatureState = $signatureStates[$signatureByte] }
    return [ordered]@{ productStateHex = $stateHex; realTimeScanner = $scannerState; signatures = $signatureState }
}

function Get-SecurityCenterProducts {
    param([string]$ClassName)
    $productFacts = @()
    foreach ($securityProduct in @(Get-CimInstance -OperationTimeoutSec $script:CimOperationTimeoutSeconds -Namespace 'root\SecurityCenter2' -ClassName $ClassName)) {
        $productFacts += [ordered]@{
            displayName = $securityProduct.displayName
            state = ConvertFrom-ProductState -ProductState ([int]$securityProduct.productState)
        }
    }
    return , $productFacts
}

function Get-DefenderStatusFacts {
    $defenderStatus = Get-MpComputerStatus
    $statusFacts = [ordered]@{}
    foreach ($propertyName in @('AMRunningMode', 'AMServiceEnabled', 'AntivirusEnabled', 'AntispywareEnabled', 'RealTimeProtectionEnabled', 'BehaviorMonitorEnabled', 'IoavProtectionEnabled', 'OnAccessProtectionEnabled', 'NISEnabled', 'IsTamperProtected', 'AMProductVersion', 'AntivirusSignatureAge')) {
        $statusFacts[$propertyName] = Get-PropertyIfPresent -SourceObject $defenderStatus -PropertyName $propertyName
    }
    return $statusFacts
}

function Get-DefenderPreferenceFacts {
    <# Attack surface reduction rules, by their published identifiers; the
       exclusion lists are deliberately not read. #>
    $defenderPreferences = Get-MpPreference
    $preferenceFacts = [ordered]@{}
    foreach ($propertyName in @('AttackSurfaceReductionRules_Ids', 'AttackSurfaceReductionRules_Actions', 'EnableControlledFolderAccess', 'EnableNetworkProtection', 'PUAProtection')) {
        $preferenceFacts[$propertyName] = Get-PropertyIfPresent -SourceObject $defenderPreferences -PropertyName $propertyName
    }
    return $preferenceFacts
}

function Get-KnownSecurityServiceFacts {
    $servicesByName = @{}
    foreach ($foundService in @(Get-Service)) { $servicesByName[$foundService.Name] = $foundService }
    $serviceFacts = @()
    foreach ($serviceName in $knownSecurityServices.Keys) {
        if ($servicesByName.ContainsKey($serviceName)) {
            $serviceFacts += [ordered]@{ service = $serviceName; product = $knownSecurityServices[$serviceName]; status = [string]$servicesByName[$serviceName].Status }
        }
    }
    return [ordered]@{ servicesLookedFor = @($knownSecurityServices.Keys); servicesPresent = $serviceFacts }
}

function Invoke-ChildProbe {
    <# Starts one probe in a new hidden process and waits a bounded time; a
       probe still running then is stopped. The raw output files hold paths
       with the user name, so they are read into the results, where
       placeholders replace it, and removed whatever happened. #>
    param([hashtable]$Experiment, [string]$ProbeName, [string]$ExecutablePath, [string]$ArgumentText)
    $resultsFolderPath = $Experiment.Session.ResultsFolderPath
    $outputFiles = @(
        @{ Key = 'standardOutput'; Path = (Join-Path $resultsFolderPath ($ProbeName + '-output.txt')) },
        @{ Key = 'standardError'; Path = (Join-Path $resultsFolderPath ($ProbeName + '-errors.txt')) }
    )
    $probeFacts = [ordered]@{ started = $false; stoppedAtTimeLimit = $false }
    $childProcess = $null
    try {
        $childProcess = Start-Process -FilePath $ExecutablePath -ArgumentList $ArgumentText -NoNewWindow -PassThru -RedirectStandardOutput $outputFiles[0].Path -RedirectStandardError $outputFiles[1].Path
        $probeFacts.started = $true
        # Reading the process handle keeps the exit code available after exit.
        $childProcess.Handle | Out-Null
        # Waiting on the object, not the identifier, so a probe that has
        # already exited is not mistaken for a missing process.
        Wait-Process -InputObject $childProcess -Timeout $childProcessWaitLimitSeconds -ErrorAction Stop
        $probeFacts.exitCode = $childProcess.ExitCode
    }
    catch {
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName ('start or wait for ' + $ProbeName) -CaughtError $caughtError
        $probeFacts.startOrWaitProblem = Protect-ExternalName -ExternalName $caughtError.Exception.Message
    }
    finally {
        if ($null -ne $childProcess -and -not $childProcess.HasExited) {
            try {
                Stop-Process -InputObject $childProcess -Force
                $probeFacts.stoppedAtTimeLimit = $true
                Wait-Process -InputObject $childProcess -Timeout 5 -ErrorAction Stop
            }
            catch {
                $caughtError = $_
                Add-ExperimentProblem -Experiment $Experiment -StepName ('stop ' + $ProbeName + ' after the time limit') -CaughtError $caughtError
            }
        }
        foreach ($outputFile in $outputFiles) {
            if (Test-Path -LiteralPath $outputFile.Path) {
                try {
                    $probeFacts[$outputFile.Key] = @(Get-Content -LiteralPath $outputFile.Path -TotalCount 40)
                    Remove-Item -LiteralPath $outputFile.Path
                }
                catch {
                    $caughtError = $_
                    Add-ExperimentProblem -Experiment $Experiment -StepName ('read and remove ' + (Split-Path -Leaf $outputFile.Path) + '; it is left out of the zip') -CaughtError $caughtError
                }
            }
        }
    }
    return $probeFacts
}

function Test-UnsignedScriptProbes {
    param([hashtable]$Experiment)
    $resultsFolderPath = $Experiment.Session.ResultsFolderPath
    $scriptProbePath = Join-Path $resultsFolderPath 'probe-unsigned-script.ps1'
    $batchProbePath = Join-Path $resultsFolderPath 'probe-unsigned-batch.cmd'
    $probeFacts = [ordered]@{
        note = 'Both probes were written by this kit, so they carry no mark of the web; they test the policy for files made on this machine.'
    }
    try {
        Set-Content -LiteralPath $scriptProbePath -Value 'Write-Output (''probe script ran, language mode '' + $ExecutionContext.SessionState.LanguageMode)' -Encoding ASCII
        Set-Content -LiteralPath $batchProbePath -Value '@echo probe batch file ran' -Encoding ASCII
        $probeFacts.powerShellScript = Invoke-ChildProbe -Experiment $Experiment -ProbeName 'probe-unsigned-script' -ExecutablePath (Join-Path $PSHOME 'powershell.exe') -ArgumentText ('-NoProfile -NonInteractive -File "' + $scriptProbePath + '"')
        $probeFacts.batchFile = Invoke-ChildProbe -Experiment $Experiment -ProbeName 'probe-unsigned-batch' -ExecutablePath (Join-Path $env:SystemRoot 'System32\cmd.exe') -ArgumentText ('/d /c "' + $batchProbePath + '"')
    }
    finally {
        # The probes go whatever happened. Only the kit's JSON files are
        # zipped, so a probe that cannot be removed is still never sent.
        foreach ($probePath in @($scriptProbePath, $batchProbePath)) {
            if (Test-Path -LiteralPath $probePath) {
                try {
                    Remove-Item -LiteralPath $probePath
                }
                catch {
                    $caughtError = $_
                    Add-ExperimentProblem -Experiment $Experiment -StepName ('remove the probe file ' + (Split-Path -Leaf $probePath)) -CaughtError $caughtError
                }
            }
        }
        $probeFacts.probeFilesRemoved = -not ((Test-Path -LiteralPath $scriptProbePath) -or (Test-Path -LiteralPath $batchProbePath))
    }
    return $probeFacts
}

function Test-ProbeTaskPresent {
    <# True or false for the probe task; any error other than not found is
       recorded and treated as present, so nothing unknown is touched. #>
    param([hashtable]$Experiment)
    try {
        Get-ScheduledTask -TaskName $probeTaskName -TaskPath '\' -ErrorAction Stop | Out-Null
        return $true
    }
    catch {
        $caughtError = $_
        if ([string]$caughtError.FullyQualifiedErrorId -like 'CmdletizationQuery_NotFound*') { return $false }
        Add-ExperimentProblem -Experiment $Experiment -StepName 'look for the probe task' -CaughtError $caughtError
        return $true
    }
}

function Test-ScheduledTaskRegistration {
    <# Registers one task for this account, disabled, with no trigger and an
       action that would only open Notepad, checks it was registered, and
       removes it in a finally block. It is never run. #>
    param([hashtable]$Experiment)
    $taskFacts = [ordered]@{ taskName = $probeTaskName; registered = $false; foundAfterRegistration = $false; removed = $false; verifiedGone = $false }
    if (Test-ProbeTaskPresent -Experiment $Experiment) {
        # A task of that name that this run did not make is left alone.
        $taskFacts.skippedReason = 'a task with the probe name already exists, or could not be looked for; nothing was touched'
        return $taskFacts
    }
    $taskAction = New-ScheduledTaskAction -Execute (Join-Path $env:SystemRoot 'System32\notepad.exe')
    $disabledSettings = New-ScheduledTaskSettingsSet -Disable
    try {
        Register-ScheduledTask -TaskName $probeTaskName -TaskPath '\' -Action $taskAction -Settings $disabledSettings -Description 'tfii experiment 15: disabled, never run, removed straight after registration' | Out-Null
        $taskFacts.registered = $true
        $taskFacts.foundAfterRegistration = Test-ProbeTaskPresent -Experiment $Experiment
    }
    catch {
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName 'register the disabled probe task' -CaughtError $caughtError
        $taskFacts.registrationRefusal = Protect-ExternalName -ExternalName $caughtError.Exception.Message
    }
    finally {
        if ($taskFacts.registered) {
            try {
                Unregister-ScheduledTask -TaskName $probeTaskName -TaskPath '\' -Confirm:$false
                $taskFacts.removed = $true
            }
            catch {
                $caughtError = $_
                Add-ExperimentProblem -Experiment $Experiment -StepName 'remove the probe task' -CaughtError $caughtError
            }
            $taskFacts.verifiedGone = -not (Test-ProbeTaskPresent -Experiment $Experiment)
            if (-not $taskFacts.verifiedGone) {
                Write-Host ('The probe task "' + $probeTaskName + '" could not be removed. Please delete it in Task Scheduler (Task Scheduler Library).') -ForegroundColor Red
            }
        }
    }
    return $taskFacts
}

Write-Host ''
Write-Host 'tfii experiment 15: the machine''s policies' -ForegroundColor Green
Write-Host 'This reads policies and settings and changes nothing. It takes about a minute.'

$isStandalone = $null -eq $ExperimentSession
if ($isStandalone) { $ExperimentSession = New-ExperimentSession }
$experiment = Start-ExperimentRecord -ExperimentSession $ExperimentSession -ScriptName 'Invoke-Experiment15Policies.ps1' -ResultFileName 'experiment-15-policies.json'

$findings = [ordered]@{}
$findings.operatingSystem = Invoke-RecordedStep -Experiment $experiment -StepName 'Windows version and edition' -StepScript { Get-OperatingSystemFacts -Experiment $experiment }
$findings.deviceJoin = Invoke-RecordedStep -Experiment $experiment -StepName 'domain and Entra ID join state' -StepScript { Get-DeviceJoinFacts }
$findings.sessionIntegrity = Invoke-RecordedStep -Experiment $experiment -StepName 'this session''s integrity level' -StepScript { Get-SessionIntegrityFacts }
$findings.powerShell = Invoke-RecordedStep -Experiment $experiment -StepName 'PowerShell execution policy and language mode' -StepScript { Get-PowerShellFacts -Experiment $experiment }
$findings.appLocker = Invoke-RecordedStep -Experiment $experiment -StepName 'AppLocker effective policy' -StepScript { Get-AppLockerFacts -Experiment $experiment }
$findings.codeIntegrity = Invoke-RecordedStep -Experiment $experiment -StepName 'Application Control and Device Guard' -StepScript { Get-CodeIntegrityFacts -Experiment $experiment }
$findings.executionRestrictions = Invoke-RecordedStep -Experiment $experiment -StepName 'Software Restriction Policies and Explorer run restrictions' -StepScript { Get-ExecutionRestrictionFacts -Experiment $experiment }
$findings.smartScreen = Invoke-RecordedStep -Experiment $experiment -StepName 'SmartScreen and Smart App Control' -StepScript { Get-SmartScreenFacts -Experiment $experiment }
$browserFindings = [ordered]@{}
foreach ($browserDefinition in $browserDefinitions) {
    $browserFindings[$browserDefinition.Name] = Invoke-RecordedStep -Experiment $experiment -StepName ($browserDefinition.Name + ' policies and native messaging hosts') -StepScript { Get-BrowserFacts -Experiment $experiment -BrowserDefinition $browserDefinition }
}
$findings.browsers = $browserFindings
# Policies delivered from the cloud (Edge management service, Chrome
# browser cloud management) are not in the registry; the policy page shows
# them all.
$policyPageCounts = [ordered]@{}
foreach ($policyPage in @(@{ Name = 'Edge'; Address = 'edge://policy' }, @{ Name = 'Chrome'; Address = 'chrome://policy' })) {
    $policyPageCounts[$policyPage.Name] = Read-AuthorAnswer -Experiment $experiment -QuestionIdentifier ($policyPage.Name + ' policy page count') `
        -QuestionText ('If you use ' + $policyPage.Name + ', open ' + $policyPage.Address + ' in it. How many policies does the page list, and how many of them show Cloud as their source? ' +
            'Type the two numbers (for example: 42, 3), or type not used.')
}
$findings.policyPageCountsByAuthor = $policyPageCounts
$findings.taskScheduler = Invoke-RecordedStep -Experiment $experiment -StepName 'Task Scheduler policies' -StepScript { Get-TaskSchedulerFacts -Experiment $experiment }
$findings.endpointSecurity = [ordered]@{
    antivirusProducts = Invoke-RecordedStep -Experiment $experiment -StepName 'Security Center antivirus products' -StepScript { Get-SecurityCenterProducts -ClassName 'AntiVirusProduct' }
    antispywareProducts = Invoke-RecordedStep -Experiment $experiment -StepName 'Security Center antispyware products' -StepScript { Get-SecurityCenterProducts -ClassName 'AntiSpywareProduct' }
    firewallProducts = Invoke-RecordedStep -Experiment $experiment -StepName 'Security Center firewall products' -StepScript { Get-SecurityCenterProducts -ClassName 'FirewallProduct' }
    defenderStatus = Invoke-RecordedStep -Experiment $experiment -StepName 'Microsoft Defender status' -StepScript { Get-DefenderStatusFacts }
    defenderPreferences = Invoke-RecordedStep -Experiment $experiment -StepName 'Microsoft Defender attack surface reduction rules' -StepScript { Get-DefenderPreferenceFacts }
    knownServices = Invoke-RecordedStep -Experiment $experiment -StepName 'endpoint security services present' -StepScript { Get-KnownSecurityServiceFacts }
}

$findings.unsignedExecutable = [ordered]@{
    tested = $false
    reason = 'The kit builds and downloads no executable. AppLocker''s Exe rules, Application Control''s user mode enforcement, Smart App Control and SmartScreen above show whether an unsigned executable would run from the user''s folders.'
}
$findings.lowLevelKeyboardHook = [ordered]@{
    tested = $false
    reason = 'Installing a low level keyboard hook from PowerShell needs a Windows function declared in C# source that PowerShell compiles, and this kit compiles nothing. Experiment 12 tests the hook with tfii''s own executable; the endpoint security products above are what experiment 15 can record about it.'
}

$runUnsignedProbes = Read-YesNoAnswer -Experiment $experiment -QuestionIdentifier 'opt in: unsigned script probes' -DefaultAnswer $false `
    -Explanation ('Optional active test. A yes writes two tiny unsigned files into the results folder, a PowerShell script and a batch file that each print one line, ' +
        'and starts each once in a new process without changing the execution policy, recording whether it ran or what stopped it. Both files are deleted afterwards. ' +
        'Endpoint security may notice this; that is part of what is recorded. Nothing else is changed.') `
    -QuestionText 'Run the unsigned script probes?'
if ($runUnsignedProbes) {
    $findings.unsignedScriptProbes = Invoke-RecordedStep -Experiment $experiment -StepName 'unsigned script probes' -StepScript { Test-UnsignedScriptProbes -Experiment $experiment }
}
else {
    $findings.unsignedScriptProbes = [ordered]@{ tested = $false; reason = 'not chosen' }
}

$runTaskProbe = Read-YesNoAnswer -Experiment $experiment -QuestionIdentifier 'opt in: scheduled task probe' -DefaultAnswer $false `
    -Explanation ('Optional active test. A yes registers one scheduled task for your own account named "' + $probeTaskName + '", disabled, with no trigger, ' +
        'whose only action would be to open Notepad. It is never run, it is removed straight after it is registered, and the kit checks it is gone. ' +
        'Endpoint security may notice a new task; that is part of what is recorded.') `
    -QuestionText 'Run the scheduled task probe?'
if ($runTaskProbe) {
    $findings.scheduledTaskProbe = Invoke-RecordedStep -Experiment $experiment -StepName 'scheduled task probe' -StepScript { Test-ScheduledTaskRegistration -Experiment $experiment }
}
else {
    $findings.scheduledTaskProbe = [ordered]@{ tested = $false; reason = 'not chosen' }
}

Read-AuthorAnswer -Experiment $experiment -QuestionIdentifier 'endpoint security during experiment 15' `
    -QuestionText 'Did endpoint security or Windows show any notice, warning or block while experiment 15 ran? If so, say which product and what it said in general terms; otherwise type none.' | Out-Null

Save-ExperimentRecord -Experiment $experiment -Findings $findings
if ($isStandalone) { Complete-ExperimentSession -ExperimentSession $ExperimentSession }

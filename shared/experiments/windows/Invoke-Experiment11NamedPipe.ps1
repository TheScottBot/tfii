<#
Experiment 11 of the tfii plan (docs/SPECIFICATION.md, section 17): a named
pipe restricted to the user, and who can connect to it (WD15).

What it does, through the kit's probe, with no second account and no
administrator rights:
  - a server creates a pipe whose DACL allows only the current user's SID
    (SDDL D:P(A;;GA;;;<user SID>)), with FILE_FLAG_FIRST_PIPE_INSTANCE and
    PIPE_REJECT_REMOTE_CLIENTS, and reads its security descriptor back
  - a client connects as the user; the server reads the client's user from
    its token, through ImpersonateNamedPipeClient and through
    GetNamedPipeClientProcessId with OpenProcessToken, and records whether
    each matches the user. The client allows identification only.
  - a client impersonating the anonymous token (ImpersonateAnonymousToken),
    and a client impersonating a restricted copy of its own token with the
    user's SID deny only (CreateRestrictedToken), each try to connect; both
    should be refused with access denied
  - another process tries to create a pipe of the same name, with and
    without FILE_FLAG_FIRST_PIPE_INSTANCE, while the server holds it; and the
    server's own creation is tried on a name another process already holds

SIDs are recorded only as their kind (<current user SID>, <logon session
SID> and so on). Nothing needs the author's hands; it takes about a minute.

What it changes: nothing. The pipes exist only while the probe runs. It
writes only its own results file and the probe, which the kit deletes at
the end.

Run it alone with .\Invoke-Experiment11NamedPipe.ps1, or through
.\Invoke-WindowsExperiments.ps1.
#>
param([hashtable]$ExperimentSession)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path $PSScriptRoot 'ExperimentKitCommon.ps1')

$serverReadySeconds = 20
$clientTimeLimitSeconds = 30
$accessDeniedCode = 5

function Protect-SidsByKind {
    <# Replaces every SID in a text with its kind; well known SIDs and the
       SDDL abbreviations (SY, BA, OW and so on) say no more than their kind,
       so they stay. #>
    param([string]$Text, [string]$UserSid)
    if ([string]::IsNullOrEmpty($Text)) { return $Text }
    $protectedText = $Text
    if ($UserSid) { $protectedText = $protectedText.Replace($UserSid, '<current user SID>') }
    $protectedText = $protectedText -replace 'S-1-5-21-\d+-\d+-\d+-(\d{1,3})(?!\d)', '<account SID with well known RID $1>'
    $protectedText = $protectedText -replace 'S-1-5-21-\d+-\d+-\d+-\d+', '<other account SID>'
    $protectedText = $protectedText -replace 'S-1-12-1-\d+-\d+-\d+-\d+', '<Entra ID account SID>'
    $protectedText = $protectedText -replace 'S-1-5-5-\d+-\d+', '<logon session SID>'
    $protectedText = $protectedText -replace 'S-1-5-80-\d+(-\d+)*', '<service SID>'
    $protectedText = $protectedText -replace 'S-1-15-2-\d+(-\d+)*', '<app container SID>'
    $protectedText = $protectedText -replace 'S-1-15-3-\d+(-\d+)*', '<capability SID>'
    return $protectedText
}

function ConvertTo-PipeFinding {
    <# A probe record for the results: its fields without text, then each
       SID and descriptor by kind, and each error message. #>
    param([System.Collections.IDictionary]$ProbeRecord, [string]$UserSid)
    if ($null -eq $ProbeRecord) { return $null }
    $pipeFinding = Copy-ProbeRecord -ProbeRecord $ProbeRecord
    foreach ($fieldName in @($ProbeRecord.get_Keys())) {
        # Matched without case: the fields are sddlText, requestedSddlText,
        # userSidText, impersonatedSidText and the like.
        if ($fieldName -like '*SidText' -or $fieldName -like '*SddlText') {
            $pipeFinding[$fieldName.Substring(0, $fieldName.Length - 4)] = Protect-SidsByKind -Text $ProbeRecord[$fieldName] -UserSid $UserSid
        }
        elseif ($fieldName -ceq 'errorText' -or $fieldName -ceq 'identityText' -or $fieldName -ceq 'impersonationStepText' -or $fieldName -ceq 'requestText' -or $fieldName -ceq 'replyText' -or $fieldName -ceq 'reasonText') {
            $pipeFinding[$fieldName.Substring(0, $fieldName.Length - 4)] = Protect-ExternalName -ExternalName $ProbeRecord[$fieldName]
        }
    }
    return $pipeFinding
}

function Get-FirstRecord {
    param([object[]]$ProbeRecords, [string]$RecordKind)
    $matchingRecords = Select-ProbeRecords -ProbeRecords $ProbeRecords -RecordKind $RecordKind
    if ($matchingRecords.Count -gt 0) { return $matchingRecords[0] }
    return $null
}

function Invoke-PipeClient {
    param([hashtable]$Experiment, [string]$PipeName, [string]$IdentityName, [string]$UserSid)
    $clientRun = Invoke-ProbeOnce -Experiment $Experiment -ProbeArguments @('pipe-client', ('name=' + $PipeName), ('identity=' + $IdentityName)) -TimeLimitSeconds $clientTimeLimitSeconds
    return [ordered]@{
        identity = $IdentityName
        probeOutcome = $clientRun.Outcome
        identityTakenOn = ConvertTo-PipeFinding -ProbeRecord (Get-FirstRecord -ProbeRecords $clientRun.Records -RecordKind 'identity') -UserSid $UserSid
        connection = ConvertTo-PipeFinding -ProbeRecord (Get-FirstRecord -ProbeRecords $clientRun.Records -RecordKind 'client') -UserSid $UserSid
        exchange = ConvertTo-PipeFinding -ProbeRecord (Get-FirstRecord -ProbeRecords $clientRun.Records -RecordKind 'exchange') -UserSid $UserSid
    }
}

function Invoke-PipeCreation {
    param([hashtable]$Experiment, [string]$PipeName, [bool]$FirstInstance, [string]$UserSid)
    $creationRun = Invoke-ProbeOnce -Experiment $Experiment -ProbeArguments @('pipe-create', ('name=' + $PipeName), ('first=' + ([string]$FirstInstance).ToLowerInvariant()), 'hold=0') -TimeLimitSeconds $clientTimeLimitSeconds
    return [ordered]@{
        firstPipeInstanceFlag = $FirstInstance
        probeOutcome = $creationRun.Outcome
        instance = ConvertTo-PipeFinding -ProbeRecord (Get-FirstRecord -ProbeRecords $creationRun.Records -RecordKind 'instance') -UserSid $UserSid
    }
}

function Test-RefusedWithAccessDenied {
    param([System.Collections.IDictionary]$ConnectionFinding)
    if ($null -eq $ConnectionFinding -or -not $ConnectionFinding.attempted) { return $null }
    return (-not $ConnectionFinding.connected) -and ($ConnectionFinding.errorCode -eq $accessDeniedCode)
}

function Invoke-NamedPipeExperiment {
    param([hashtable]$Experiment)
    $results = [ordered]@{}
    $userSid = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    $nameSuffix = '{0:x8}' -f (Get-Random -Maximum 2147483647)
    $serverPipeName = 'tfii-experiment-11-' + $nameSuffix
    $heldPipeName = 'tfii-experiment-11-held-' + $nameSuffix
    $results.pipeNamePattern = 'tfii-experiment-11-<random>'

    Write-Host '- starting the pipe server'
    $serverProbe = Start-ProbeProcess -Experiment $Experiment -ProbeArguments @('pipe-server', ('name=' + $serverPipeName), 'seconds=300')
    if (-not $serverProbe.Started) {
        $results.skippedReason = 'The probe could not be started: ' + $serverProbe.StartProblem
        return $results
    }
    $serverReady = $null
    $clients = @()
    $squatting = @()
    try {
        $serverReady = Wait-ProbeRecord -RunningProgram $serverProbe -RecordKind 'ready' -TimeLimitSeconds $serverReadySeconds
        if ($null -ne $serverReady -and $serverReady.created) {
            foreach ($identityName in @('anonymous', 'restricted', 'user')) {
                Write-Host ('- connecting as ' + $identityName)
                $clients += , (Invoke-PipeClient -Experiment $Experiment -PipeName $serverPipeName -IdentityName $identityName -UserSid $userSid)
            }
            Write-Host '- creating a pipe of the same name from another process'
            $squatting += , (Invoke-PipeCreation -Experiment $Experiment -PipeName $serverPipeName -FirstInstance $true -UserSid $userSid)
            $squatting += , (Invoke-PipeCreation -Experiment $Experiment -PipeName $serverPipeName -FirstInstance $false -UserSid $userSid)
        }
    }
    finally {
        $serverRun = Complete-RedirectedProgram -Experiment $Experiment -RunningProgram $serverProbe -TimeLimitSeconds 15 -StepName 'pipe server' -SendStop
    }
    $results.serverProbeOutcome = $serverRun.Outcome
    $results.server = ConvertTo-PipeFinding -ProbeRecord (Get-FirstRecord -ProbeRecords $serverRun.Records -RecordKind 'server') -UserSid $userSid
    $results.descriptorReadBack = ConvertTo-PipeFinding -ProbeRecord (Get-FirstRecord -ProbeRecords $serverRun.Records -RecordKind 'descriptor') -UserSid $userSid
    $serverConnections = @()
    foreach ($connectionRecord in (Select-ProbeRecords -ProbeRecords $serverRun.Records -RecordKind 'connection')) {
        $serverConnections += , (ConvertTo-PipeFinding -ProbeRecord $connectionRecord -UserSid $userSid)
    }
    $results.connectionsTheServerAccepted = $serverConnections
    $results.clients = $clients
    $results.sameNameWhileServerHoldsIt = $squatting

    # The server's side of a squat: another process holds a name first, and
    # a creation with FILE_FLAG_FIRST_PIPE_INSTANCE is tried on it.
    Write-Host '- holding a pipe name in one process and creating it again in another'
    $holderProbe = Start-ProbeProcess -Experiment $Experiment -ProbeArguments @('pipe-create', ('name=' + $heldPipeName), 'first=false', 'hold=60')
    $heldNameFacts = [ordered]@{ holderStarted = $holderProbe.Started }
    if ($holderProbe.Started) {
        try {
            $holderReady = Wait-ProbeRecord -RunningProgram $holderProbe -RecordKind 'ready' -TimeLimitSeconds $serverReadySeconds
            $heldNameFacts.holderCreated = $null -ne $holderReady
            if ($null -ne $holderReady) {
                $heldNameFacts.firstInstanceOnHeldName = Invoke-PipeCreation -Experiment $Experiment -PipeName $heldPipeName -FirstInstance $true -UserSid $userSid
            }
        }
        finally {
            $holderRun = Complete-RedirectedProgram -Experiment $Experiment -RunningProgram $holderProbe -TimeLimitSeconds 15 -StepName 'pipe name holder' -SendStop
            $heldNameFacts.holderProbeOutcome = $holderRun.Outcome
        }
    }
    $results.serverCreationOnANameAnotherProcessHolds = $heldNameFacts

    $userClient = @($clients | Where-Object { $_.identity -eq 'user' })
    $anonymousClient = @($clients | Where-Object { $_.identity -eq 'anonymous' })
    $restrictedClient = @($clients | Where-Object { $_.identity -eq 'restricted' })
    $verdicts = [ordered]@{}
    if ($userClient.Count -gt 0 -and $null -ne $userClient[0].connection) { $verdicts.userConnected = [bool]$userClient[0].connection.connected }
    # Each client sends hello as its identity, so an accepted connection is
    # matched to its client by what it sent, not by its order.
    $userConnections = @($serverConnections | Where-Object { $_.Contains('request') -and $_['request'] -ceq 'hello as user' })
    if ($userConnections.Count -gt 0) {
        $verdicts.serverReadTheUserThroughImpersonation = [bool]$userConnections[0].impersonatedMatchesUser
        $verdicts.serverReadTheUserThroughTheClientProcessToken = [bool]$userConnections[0].processMatchesUser
        if ($userClient.Count -gt 0 -and $null -ne $userClient[0].connection) {
            $verdicts.clientProcessIdMatches = $userConnections[0].clientProcessId -eq $userClient[0].connection.clientProcessId
        }
    }
    $verdicts.connectionsAccepted = $serverConnections.Count
    $verdicts.connectionsAcceptedFromTheUser = $userConnections.Count
    $verdicts.connectionsAcceptedFromRefusedIdentities = @($serverConnections | Where-Object { $_.Contains('request') -and ($_['request'] -ceq 'hello as anonymous' -or $_['request'] -ceq 'hello as restricted') }).Count
    # Refused with access denied is the expected result; a client that never
    # reached the open (its identity refused, or a step that failed) is
    # recorded as not connected, with its reason in clients, not as a pass.
    if ($anonymousClient.Count -gt 0) {
        $verdicts.anonymousRefusedWithAccessDenied = Test-RefusedWithAccessDenied -ConnectionFinding $anonymousClient[0].connection
        $verdicts.anonymousConnected = ($null -ne $anonymousClient[0].connection) -and [bool]$anonymousClient[0].connection.connected
    }
    if ($restrictedClient.Count -gt 0) {
        $verdicts.restrictedTokenRefusedWithAccessDenied = Test-RefusedWithAccessDenied -ConnectionFinding $restrictedClient[0].connection
        $verdicts.restrictedTokenConnected = ($null -ne $restrictedClient[0].connection) -and [bool]$restrictedClient[0].connection.connected
    }
    if ($squatting.Count -gt 0 -and $null -ne $squatting[0].instance) { $verdicts.firstInstanceRefusedWhileServerHoldsName = -not $squatting[0].instance.created }
    if ($squatting.Count -gt 1 -and $null -ne $squatting[1].instance) { $verdicts.sameUserCanAddAnInstanceWithoutTheFlag = [bool]$squatting[1].instance.created }
    if ($heldNameFacts.Contains('firstInstanceOnHeldName') -and $null -ne $heldNameFacts.firstInstanceOnHeldName.instance) {
        $verdicts.serverCreationRefusedOnHeldName = -not $heldNameFacts.firstInstanceOnHeldName.instance.created
    }
    $results.verdicts = $verdicts
    return $results
}

Invoke-ProbeExperiment -ExperimentSession $ExperimentSession -ExperimentNumber '11' -ScriptName 'Invoke-Experiment11NamedPipe.ps1' `
    -ResultFileName 'experiment-11-named-pipe.json' `
    -IntroductionLines @(
        'a named pipe restricted to the user',
        'This creates a named pipe only your account may open, connects to it, and checks that other identities are refused. It changes nothing.',
        'It takes about a minute and needs nothing from you.') `
    -ExperimentBody { param([hashtable]$Experiment) Invoke-NamedPipeExperiment -Experiment $Experiment }

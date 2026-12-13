<#
Experiment 17 of the tfii plan (docs/SPECIFICATION.md, section 17): experiment
16 repeated on Windows through UI Automation, with no elevation, for Edge
first, then Chrome, then Firefox, whichever are running (WD22, WF21).

What it reads, through UI Automation only:
  - each browser window, including minimised ones: its class, its state,
    and its title as a length and character categories, never the text
  - each window's tab strip and tabs: control type, whether selected,
    supported patterns, whether scrolled out of view, and each title as a
    length and character categories, never the text
  - whether the address field exposes a value, and only that value's scheme
  - node counts and walk time per window
  - whether a window can be told to be private, and how
  - the browsers' processes' CPU time and memory, before, during and after
    repeated reads, at 10 and then 100 tabs
  - which UI Automation events arrive on the tab strips while the author
    uses the tabs, as event types and times, never names
The walk never enters a Document control, so no page content is read.
Titles are recorded in full only with the -IncludeTitles switch.

What it changes: nothing. No policy, registry value, setting or browser
profile is written. It writes only its own results file. The author is asked
to open, switch and close tabs, and to look at the browser's accessibility
page. Two optional steps are asked first and skipped unless the author says
yes: opening blank tabs for the cost measurement, and selecting a background
tab to see whether the browser comes to the front.

Watching events needs a callback that UI Automation can call on its own
thread, where a PowerShell script block cannot run. The callback is built in
memory from .NET expression trees: it only puts each event on a queue that
this script reads afterwards. Nothing is compiled to disk or downloaded.

Loading UI Automation needs Add-Type -AssemblyName, which PowerShell's own
logging marks as suspicious content (event 4104) even when script block
logging is off. It only loads two assemblies that ship with Windows; there
is no other supported way to load them from a script.

Run it alone with .\Invoke-Experiment17BrowserTabs.ps1 [-IncludeTitles], or
through .\Invoke-WindowsExperiments.ps1.
#>
param([hashtable]$ExperimentSession, [switch]$IncludeTitles)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path $PSScriptRoot 'ExperimentKitCommon.ps1')

# Bounds on every walk, wait and list, so a large or unresponsive browser
# cannot hold the experiment indefinitely.
$walkDepthLimit = 30
$walkNodeLimit = 6000
$topLevelWindowLimit = 500
$windowsPerBrowserLimit = 40
$readFailureRecordLimit = 5
$idleSampleSeconds = 10
$repeatedReadCount = 20
$repeatedReadIntervalMilliseconds = 1000
$tabSettleSeconds = 10
$tabOpeningLimit = 100
$tabOpeningPauseMilliseconds = 300
$eventWatchSeconds = 90
$eventRecordLimit = 2000
$focusSettleMilliseconds = 2000

$browserDefinitions = @(
    @{ Name = 'Edge'; ProcessName = 'msedge'; IsChromium = $true; AccessibilityPage = 'edge://accessibility'; NewTabArgumentPrefix = ''; PrivateWindowName = 'InPrivate window' },
    @{ Name = 'Chrome'; ProcessName = 'chrome'; IsChromium = $true; AccessibilityPage = 'chrome://accessibility'; NewTabArgumentPrefix = ''; PrivateWindowName = 'Incognito window' },
    @{ Name = 'Firefox'; ProcessName = 'firefox'; IsChromium = $false; AccessibilityPage = $null; NewTabArgumentPrefix = '-new-tab '; PrivateWindowName = 'private window' }
)

# Experiment 16 found Firefox marks a private window only in its title.
# These are the English words each browser uses; a match is recorded by
# which word matched, never with the text around it.
$privateWindowMarkers = @('InPrivate', 'Incognito', 'Private Browsing')

$eventInstructions = @(
    @{ AtSecond = 0; Text = 'Open a new tab (Ctrl+T).' },
    @{ AtSecond = 15; Text = 'Switch to another tab by clicking it.' },
    @{ AtSecond = 30; Text = 'In the current tab, go to another page (type an address, or click a link).' },
    @{ AtSecond = 45; Text = 'Drag a tab to a new place in the tab strip.' },
    @{ AtSecond = 60; Text = 'Close a tab (Ctrl+W).' },
    @{ AtSecond = 75; Text = 'Do anything else you like with tabs until the time is up.' }
)

function Get-CharacterScriptCategory {
    <# A coarse category for one UTF-16 unit, enough to tell which scripts a
       title uses without recording the title. #>
    param([char]$Character)
    if ([char]::IsLowSurrogate($Character)) { return $null }
    if ([char]::IsHighSurrogate($Character)) { return 'outside the basic plane (emoji, rarer scripts)' }
    if ([char]::IsWhiteSpace($Character)) { return 'space' }
    if ([char]::IsDigit($Character)) { return 'digit' }
    if ([char]::IsPunctuation($Character) -or [char]::IsSymbol($Character)) { return 'punctuation or symbol' }
    if ([char]::IsControl($Character)) { return 'control' }
    $codePoint = [int]$Character
    $scriptRanges = @(
        @{ First = 0x0041; Last = 0x024F; Name = 'Latin' },
        @{ First = 0x1E00; Last = 0x1EFF; Name = 'Latin' },
        @{ First = 0x0370; Last = 0x03FF; Name = 'Greek' },
        @{ First = 0x0400; Last = 0x052F; Name = 'Cyrillic' },
        @{ First = 0x0590; Last = 0x05FF; Name = 'Hebrew' },
        @{ First = 0x0600; Last = 0x06FF; Name = 'Arabic' },
        @{ First = 0x0900; Last = 0x097F; Name = 'Devanagari' },
        @{ First = 0x0E00; Last = 0x0E7F; Name = 'Thai' },
        @{ First = 0x3040; Last = 0x30FF; Name = 'Japanese kana' },
        @{ First = 0x3400; Last = 0x4DBF; Name = 'CJK ideographs' },
        @{ First = 0x4E00; Last = 0x9FFF; Name = 'CJK ideographs' },
        @{ First = 0xAC00; Last = 0xD7AF; Name = 'Hangul' },
        @{ First = 0xFF00; Last = 0xFFEF; Name = 'full width forms' }
    )
    foreach ($scriptRange in $scriptRanges) {
        if ($codePoint -ge $scriptRange.First -and $codePoint -le $scriptRange.Last) { return $scriptRange.Name }
    }
    return 'other letters or marks'
}

function Get-TextDescription {
    <# A text as its length and the count of each character category; the
       text itself only when the author chose -IncludeTitles. #>
    param([string]$Text)
    $categoryCounts = [ordered]@{}
    if ($null -eq $Text) { $Text = '' }
    for ($characterIndex = 0; $characterIndex -lt $Text.Length; $characterIndex++) {
        $categoryName = Get-CharacterScriptCategory -Character $Text[$characterIndex]
        if ($null -eq $categoryName) { continue }
        if ($null -eq $categoryCounts[$categoryName]) { $categoryCounts[$categoryName] = 1 } else { $categoryCounts[$categoryName] += 1 }
    }
    $textDescription = [ordered]@{ length = $Text.Length; characterCategories = $categoryCounts }
    if ($IncludeTitles) { $textDescription.text = $Text }
    return $textDescription
}

function Get-PrivateMarkersIn {
    param([string]$Text)
    $foundMarkers = @()
    if ($null -eq $Text) { return $foundMarkers }
    foreach ($privateMarker in $privateWindowMarkers) {
        if ($Text -like ('*' + $privateMarker + '*')) { $foundMarkers += $privateMarker }
    }
    return $foundMarkers
}

function Get-AddressScheme {
    <# Only the scheme is kept. Chromium hides https:// in the address field
       while it is not focused, which is told apart from an empty field. #>
    param([string]$AddressText)
    if ([string]::IsNullOrEmpty($AddressText)) { return 'empty' }
    if ($AddressText -match '^([A-Za-z][A-Za-z0-9+.-]*)://') { return $Matches[1].ToLowerInvariant() }
    if ($AddressText -match '^(about|edge|chrome|data|javascript|mailto|view-source|blob|file):') { return $Matches[1].ToLowerInvariant() }
    if ($AddressText -notmatch '\s' -and $AddressText -match '^[^/]+\.[^/]+') { return 'none shown; the text looks like an address with its scheme hidden' }
    return 'none shown'
}

function Get-BrowserProcesses {
    param([hashtable]$Experiment, [string]$ProcessName)
    try {
        return @(Get-Process -Name $ProcessName -ErrorAction Stop)
    }
    catch {
        $caughtError = $_
        if ([string]$caughtError.FullyQualifiedErrorId -like 'NoProcessFoundForGivenName*') { return @() }
        Add-ExperimentProblem -Experiment $Experiment -StepName ('list the ' + $ProcessName + ' processes') -CaughtError $caughtError
        return @()
    }
}

function Get-BrowserProcessUsage {
    <# The sum over every process of the browser, since Chromium and Firefox
       spread one browser over many processes. #>
    param([hashtable]$Experiment, [string]$ProcessName)
    $processUsage = [ordered]@{ processCount = 0; cpuMilliseconds = 0.0; workingSetBytes = [long]0; privateBytes = [long]0; processesNotReadable = 0 }
    foreach ($browserProcess in @(Get-BrowserProcesses -Experiment $Experiment -ProcessName $ProcessName)) {
        try {
            $processorMilliseconds = $browserProcess.TotalProcessorTime.TotalMilliseconds
            $processUsage.processCount += 1
            $processUsage.cpuMilliseconds += $processorMilliseconds
            $processUsage.workingSetBytes += $browserProcess.WorkingSet64
            $processUsage.privateBytes += $browserProcess.PrivateMemorySize64
        }
        catch {
            # A process that exits while it is read is counted, not an error.
            $processUsage.processesNotReadable += 1
        }
    }
    return $processUsage
}

function Measure-IdleUsage {
    <# The browser's CPU use and memory over a quiet period with no reading. #>
    param([hashtable]$Experiment, [string]$ProcessName)
    $usageBefore = Get-BrowserProcessUsage -Experiment $Experiment -ProcessName $ProcessName
    $idleStopwatch = [System.Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds $idleSampleSeconds
    $usageAfter = Get-BrowserProcessUsage -Experiment $Experiment -ProcessName $ProcessName
    $elapsedSeconds = $idleStopwatch.Elapsed.TotalSeconds
    $cpuMillisecondsPerSecond = ($usageAfter.cpuMilliseconds - $usageBefore.cpuMilliseconds) / $elapsedSeconds
    return [ordered]@{
        seconds = [math]::Round($elapsedSeconds, 2)
        cpuPercentOfOneCore = [math]::Round($cpuMillisecondsPerSecond / 10, 2)
        workingSetMegabytes = [math]::Round($usageAfter.workingSetBytes / 1MB, 1)
        privateMegabytes = [math]::Round($usageAfter.privateBytes / 1MB, 1)
        processCountBefore = $usageBefore.processCount
        processCountAfter = $usageAfter.processCount
        processesNotReadable = $usageAfter.processesNotReadable
    }
}

function Get-BrowserWindowElements {
    <# The top level windows of the browser's processes, minimised ones
       included, taken from the desktop's children. #>
    param([hashtable]$Experiment, [int[]]$ProcessIdentifiers)
    $rootElement = [System.Windows.Automation.AutomationElement]::RootElement
    $treeWalker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    $windowElements = @()
    $topLevelCount = 0
    $topLevelElement = $treeWalker.GetFirstChild($rootElement)
    while ($null -ne $topLevelElement) {
        $topLevelCount += 1
        if ($topLevelCount -gt $topLevelWindowLimit) {
            Add-ExperimentProblem -Experiment $Experiment -StepName ('list top level windows: stopped at the limit of ' + $topLevelWindowLimit) -CaughtError 'limit reached'
            break
        }
        try {
            if ($ProcessIdentifiers -contains $topLevelElement.Current.ProcessId) {
                if ($windowElements.Count -ge $windowsPerBrowserLimit) {
                    Add-ExperimentProblem -Experiment $Experiment -StepName ('list browser windows: stopped at the limit of ' + $windowsPerBrowserLimit) -CaughtError 'limit reached'
                    break
                }
                $windowElements += $topLevelElement
            }
        }
        catch {
            $caughtError = $_
            Add-ExperimentProblem -Experiment $Experiment -StepName 'read a top level window that may have closed' -CaughtError $caughtError
        }
        $topLevelElement = $treeWalker.GetNextSibling($topLevelElement)
    }
    return , $windowElements
}

function Get-PatternIfSupported {
    param($AutomationElement, $AutomationPattern)
    $foundPattern = $null
    if ($AutomationElement.TryGetCurrentPattern($AutomationPattern, [ref]$foundPattern)) { return $foundPattern }
    return $null
}

function Get-AddressFieldFacts {
    param($FieldElement, [int]$Depth)
    $valuePattern = Get-PatternIfSupported -AutomationElement $FieldElement -AutomationPattern ([System.Windows.Automation.ValuePattern]::Pattern)
    $fieldFacts = [ordered]@{
        found = $true
        controlType = $FieldElement.Current.ControlType.ProgrammaticName
        depth = $Depth
        label = Get-TextDescription -Text $FieldElement.Current.Name
        valuePatternSupported = $null -ne $valuePattern
    }
    if ($null -ne $valuePattern) {
        $fieldValue = $valuePattern.Current.Value
        $fieldFacts.valueEmpty = [string]::IsNullOrEmpty($fieldValue)
        $fieldFacts.isReadOnly = $valuePattern.Current.IsReadOnly
        $fieldFacts.scheme = Get-AddressScheme -AddressText $fieldValue
        $fieldValue = $null
    }
    return $fieldFacts
}

function Read-WindowTree {
    <# Walks one window's control view depth first within the depth and node
       limits. A Document control is counted and never entered, so page
       content is not read; a tab item is recorded and not entered either. #>
    param([hashtable]$Experiment, $WindowElement)
    $treeWalker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    $walkStopwatch = [System.Diagnostics.Stopwatch]::StartNew()
    $pendingEntries = New-Object 'System.Collections.Generic.Stack[object]'
    $pendingEntries.Push(@{ Element = $WindowElement; Depth = 0; TabStripIndex = -1 })
    $treeReading = @{
        NodesVisited = 0; DeepestDepth = 0; NodeLimitReached = $false; DepthLimitHits = 0
        DocumentsNotEntered = 0; EditControlsFound = 0; ReadFailures = 0
        TabStrips = @(); TabEntries = @(); AddressField = $null; InterfaceMarkers = @()
    }
    while ($pendingEntries.Count -gt 0) {
        if ($treeReading.NodesVisited -ge $walkNodeLimit) {
            $treeReading.NodeLimitReached = $true
            break
        }
        $currentEntry = $pendingEntries.Pop()
        $treeReading.NodesVisited += 1
        if ($currentEntry.Depth -gt $treeReading.DeepestDepth) { $treeReading.DeepestDepth = $currentEntry.Depth }
        try {
            $currentElement = $currentEntry.Element
            $controlTypeName = $currentElement.Current.ControlType.ProgrammaticName
            if ($controlTypeName -eq 'ControlType.Document') {
                $treeReading.DocumentsNotEntered += 1
                continue
            }
            $tabStripIndexForChildren = $currentEntry.TabStripIndex
            if ($controlTypeName -eq 'ControlType.TabItem') {
                $treeReading.TabEntries += @{ Element = $currentElement; Depth = $currentEntry.Depth; TabStripIndex = $currentEntry.TabStripIndex }
                if ($currentEntry.TabStripIndex -ge 0) { $treeReading.TabStrips[$currentEntry.TabStripIndex].TabCount += 1 }
                continue
            }
            if ($controlTypeName -eq 'ControlType.Tab') {
                $treeReading.TabStrips += @{ Element = $currentElement; Depth = $currentEntry.Depth; TabCount = 0 }
                $tabStripIndexForChildren = $treeReading.TabStrips.Count - 1
            }
            if ($controlTypeName -eq 'ControlType.Edit') {
                $treeReading.EditControlsFound += 1
                if ($null -eq $treeReading.AddressField) {
                    $treeReading.AddressField = Get-AddressFieldFacts -FieldElement $currentElement -Depth $currentEntry.Depth
                }
            }
            # Names of the browser's own controls are checked for a private
            # window marker and then dropped; they are never recorded.
            foreach ($foundMarker in @(Get-PrivateMarkersIn -Text $currentElement.Current.Name)) {
                $treeReading.InterfaceMarkers += [ordered]@{ marker = $foundMarker; controlType = $controlTypeName; depth = $currentEntry.Depth }
            }
            if ($currentEntry.Depth -ge $walkDepthLimit) {
                $treeReading.DepthLimitHits += 1
                continue
            }
            $childElements = @()
            $childElement = $treeWalker.GetFirstChild($currentElement)
            while ($null -ne $childElement -and $childElements.Count -lt $walkNodeLimit) {
                $childElements += $childElement
                $childElement = $treeWalker.GetNextSibling($childElement)
            }
            # Pushed last child first, so tabs are visited in strip order.
            for ($childIndex = $childElements.Count - 1; $childIndex -ge 0; $childIndex -= 1) {
                $pendingEntries.Push(@{ Element = $childElements[$childIndex]; Depth = $currentEntry.Depth + 1; TabStripIndex = $tabStripIndexForChildren })
            }
        }
        catch {
            $caughtError = $_
            $treeReading.ReadFailures += 1
            if ($treeReading.ReadFailures -le $readFailureRecordLimit) {
                Add-ExperimentProblem -Experiment $Experiment -StepName ('read an element at depth ' + $currentEntry.Depth + ' (later failures in this walk are counted only)') -CaughtError $caughtError
            }
        }
    }
    $walkStopwatch.Stop()
    $treeReading.WalkMilliseconds = [math]::Round($walkStopwatch.Elapsed.TotalMilliseconds, 1)
    return $treeReading
}

function Get-TabFacts {
    param($TabEntry, [int]$TabIndex)
    $tabElement = $TabEntry.Element
    $supportedPatternNames = @()
    foreach ($supportedPattern in $tabElement.GetSupportedPatterns()) {
        $supportedPatternNames += ($supportedPattern.ProgrammaticName -replace 'PatternIdentifiers\.Pattern$', '')
    }
    $selectionState = 'not exposed'
    $selectionItemPattern = Get-PatternIfSupported -AutomationElement $tabElement -AutomationPattern ([System.Windows.Automation.SelectionItemPattern]::Pattern)
    if ($null -ne $selectionItemPattern) { $selectionState = $selectionItemPattern.Current.IsSelected }
    return [ordered]@{
        index = $TabIndex
        depth = $TabEntry.Depth
        tabStripIndex = $TabEntry.TabStripIndex
        controlType = $tabElement.Current.ControlType.ProgrammaticName
        isSelected = $selectionState
        isOffscreen = $tabElement.Current.IsOffscreen
        supportedPatterns = $supportedPatternNames
        title = Get-TextDescription -Text $tabElement.Current.Name
    }
}

function Get-WindowReading {
    <# One window's report, plus the elements later steps act on. #>
    param([hashtable]$Experiment, $WindowElement, [int]$WindowIndex)
    $windowName = $WindowElement.Current.Name
    $visualState = 'not exposed'
    $windowPattern = Get-PatternIfSupported -AutomationElement $WindowElement -AutomationPattern ([System.Windows.Automation.WindowPattern]::Pattern)
    if ($null -ne $windowPattern) { $visualState = [string]$windowPattern.Current.WindowVisualState }
    $treeReading = Read-WindowTree -Experiment $Experiment -WindowElement $WindowElement
    $tabFacts = @()
    $tabElements = @()
    for ($tabIndex = 0; $tabIndex -lt $treeReading.TabEntries.Count; $tabIndex++) {
        $tabEntry = $treeReading.TabEntries[$tabIndex]
        try {
            $tabFacts += Get-TabFacts -TabEntry $tabEntry -TabIndex $tabIndex
            $tabElements += $tabEntry.Element
        }
        catch {
            $caughtError = $_
            Add-ExperimentProblem -Experiment $Experiment -StepName ('read tab ' + $tabIndex + ' of window ' + $WindowIndex) -CaughtError $caughtError
        }
    }
    $tabStripFacts = @()
    $tabStripElements = @()
    foreach ($tabStrip in $treeReading.TabStrips) {
        $tabStripFacts += [ordered]@{ depth = $tabStrip.Depth; tabCount = $tabStrip.TabCount }
        $tabStripElements += $tabStrip.Element
    }
    $titleMarkers = @(Get-PrivateMarkersIn -Text $windowName)
    $addressField = $treeReading.AddressField
    if ($null -eq $addressField) { $addressField = [ordered]@{ found = $false } }
    $windowReport = [ordered]@{
        windowIndex = $WindowIndex
        className = $WindowElement.Current.ClassName
        frameworkId = $WindowElement.Current.FrameworkId
        visualState = $visualState
        isOffscreen = $WindowElement.Current.IsOffscreen
        title = Get-TextDescription -Text $windowName
        privateWindow = [ordered]@{
            markersInTitle = $titleMarkers
            markersInBrowserControls = $treeReading.InterfaceMarkers
            toldApart = ($titleMarkers.Count -gt 0) -or (@($treeReading.InterfaceMarkers).Count -gt 0)
        }
        walk = [ordered]@{
            nodesVisited = $treeReading.NodesVisited
            deepestDepth = $treeReading.DeepestDepth
            depthLimit = $walkDepthLimit
            nodeLimit = $walkNodeLimit
            nodeLimitReached = $treeReading.NodeLimitReached
            depthLimitHits = $treeReading.DepthLimitHits
            documentsNotEntered = $treeReading.DocumentsNotEntered
            readFailures = $treeReading.ReadFailures
            walkMilliseconds = $treeReading.WalkMilliseconds
        }
        tabStrips = $tabStripFacts
        tabCount = $tabFacts.Count
        tabs = $tabFacts
        editControlsFound = $treeReading.EditControlsFound
        addressField = $addressField
    }
    return @{
        Report = $windowReport
        WindowElement = $WindowElement
        TabStripElements = $tabStripElements
        TabElements = $tabElements
        TabFacts = $tabFacts
        VisualState = $visualState
    }
}

function Get-BrowserInventory {
    <# One full read of every window of one browser. #>
    param([hashtable]$Experiment, [hashtable]$BrowserDefinition)
    $processIdentifiers = @()
    foreach ($browserProcess in @(Get-BrowserProcesses -Experiment $Experiment -ProcessName $BrowserDefinition.ProcessName)) {
        $processIdentifiers += [int]$browserProcess.Id
    }
    if ($processIdentifiers.Count -eq 0) {
        return @{ Report = [ordered]@{ running = $false }; Windows = @(); ProcessIdentifiers = @() }
    }
    $inventoryStopwatch = [System.Diagnostics.Stopwatch]::StartNew()
    $windowElements = Get-BrowserWindowElements -Experiment $Experiment -ProcessIdentifiers $processIdentifiers
    $windowReadings = @()
    $windowReports = @()
    for ($windowIndex = 0; $windowIndex -lt $windowElements.Count; $windowIndex++) {
        try {
            $windowReading = Get-WindowReading -Experiment $Experiment -WindowElement $windowElements[$windowIndex] -WindowIndex $windowIndex
            $windowReadings += $windowReading
            $windowReports += $windowReading.Report
        }
        catch {
            $caughtError = $_
            Add-ExperimentProblem -Experiment $Experiment -StepName ('read ' + $BrowserDefinition.Name + ' window ' + $windowIndex) -CaughtError $caughtError
        }
    }
    $inventoryStopwatch.Stop()
    $totalTabs = 0
    $totalNodes = 0
    $windowsWithTabStrip = 0
    foreach ($windowReport in $windowReports) {
        $totalTabs += $windowReport.tabCount
        $totalNodes += $windowReport.walk.nodesVisited
        if (@($windowReport.tabStrips).Count -gt 0) { $windowsWithTabStrip += 1 }
    }
    $inventoryReport = [ordered]@{
        running = $true
        processCount = $processIdentifiers.Count
        topLevelWindowCount = $windowElements.Count
        windowsWithTabStrip = $windowsWithTabStrip
        totalTabs = $totalTabs
        totalNodesVisited = $totalNodes
        readMilliseconds = [math]::Round($inventoryStopwatch.Elapsed.TotalMilliseconds, 1)
        windows = $windowReports
    }
    return @{ Report = $inventoryReport; Windows = $windowReadings; ProcessIdentifiers = $processIdentifiers }
}

function Get-MedianValue {
    param([double[]]$Values)
    if ($Values.Count -eq 0) { return $null }
    $sortedValues = @($Values | Sort-Object)
    $middleIndex = [int][math]::Floor($sortedValues.Count / 2)
    if ($sortedValues.Count % 2 -eq 1) { return $sortedValues[$middleIndex] }
    return ($sortedValues[$middleIndex - 1] + $sortedValues[$middleIndex]) / 2
}

function Open-BlankTabs {
    <# Asks the running browser to open blank tabs, as a link from another
       program would. Only used when the author says yes. #>
    param([hashtable]$Experiment, [hashtable]$BrowserDefinition, [int]$TabCount)
    $browserProcesses = @(Get-BrowserProcesses -Experiment $Experiment -ProcessName $BrowserDefinition.ProcessName)
    if ($browserProcesses.Count -eq 0) { return 0 }
    $executablePath = $browserProcesses[0].Path
    $openedCount = 0
    for ($tabNumber = 1; $tabNumber -le [math]::Min($TabCount, $tabOpeningLimit); $tabNumber++) {
        Start-Process -FilePath $executablePath -ArgumentList ($BrowserDefinition.NewTabArgumentPrefix + 'about:blank')
        $openedCount += 1
        Start-Sleep -Milliseconds $tabOpeningPauseMilliseconds
    }
    return $openedCount
}

function Read-ChromiumAccessibilityModes {
    param([hashtable]$Experiment, [hashtable]$BrowserDefinition, [string]$Moment)
    return Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier ($BrowserDefinition.Name + ' accessibility modes, ' + $Moment) `
        -QuestionText ('In ' + $BrowserDefinition.Name + ', open a new tab and go to ' + $BrowserDefinition.AccessibilityPage + '. ' +
            'At the top of that page, which global accessibility mode boxes are ticked? Type their names (for example: native, web, text, screen reader, html), or type none. ' +
            'Then close that tab again.')
}

function Measure-ReadingCost {
    <# The browser's CPU time and memory when idle, then across repeated full
       reads, then idle again, at one tab count. #>
    param([hashtable]$Experiment, [hashtable]$BrowserDefinition, [int]$TabTarget)
    $costFacts = [ordered]@{ tabTarget = $TabTarget }
    $openTabs = Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier ('opt in: open blank tabs in ' + $BrowserDefinition.Name + ' for ' + $TabTarget) -DefaultAnswer $false `
        -Explanation ('The next measurement needs about ' + $TabTarget + ' tabs open in ' + $BrowserDefinition.Name + '. You can open them yourself, or the kit can ask ' + $BrowserDefinition.Name +
            ' to open blank tabs (about:blank), as a link from another program would. Blank tabs cost the browser less than real pages, and that is recorded.') `
        -QuestionText ('Open ' + $TabTarget + ' blank tabs for you?')
    if ($openTabs) {
        $costFacts.blankTabsOpenedByKit = Open-BlankTabs -Experiment $Experiment -BrowserDefinition $BrowserDefinition -TabCount $TabTarget
        Start-Sleep -Seconds $tabSettleSeconds
    }
    else {
        Wait-ForAuthor -Experiment $Experiment -StepIdentifier ($BrowserDefinition.Name + ' set up ' + $TabTarget + ' tabs') `
            -InstructionText ('Open tabs in ' + $BrowserDefinition.Name + ' until it has about ' + $TabTarget + ' tabs in all (holding Ctrl+T, or opening bookmarks or links, both work). Let them finish loading.') | Out-Null
        $costFacts.blankTabsOpenedByKit = 0
    }
    Write-Host ('Measuring ' + $BrowserDefinition.Name + ' at about ' + $TabTarget + ' tabs. Please leave the computer alone for about a minute.')
    $costFacts.idleBeforeReads = Measure-IdleUsage -Experiment $Experiment -ProcessName $BrowserDefinition.ProcessName
    $readRecords = @()
    $walkMillisecondsList = @()
    $cpuMillisecondsList = @()
    $usageAtStart = Get-BrowserProcessUsage -Experiment $Experiment -ProcessName $BrowserDefinition.ProcessName
    $readingStopwatch = [System.Diagnostics.Stopwatch]::StartNew()
    for ($readNumber = 1; $readNumber -le $repeatedReadCount; $readNumber++) {
        $readStartMilliseconds = $readingStopwatch.Elapsed.TotalMilliseconds
        $usageBeforeRead = Get-BrowserProcessUsage -Experiment $Experiment -ProcessName $BrowserDefinition.ProcessName
        $inventory = Get-BrowserInventory -Experiment $Experiment -BrowserDefinition $BrowserDefinition
        $usageAfterRead = Get-BrowserProcessUsage -Experiment $Experiment -ProcessName $BrowserDefinition.ProcessName
        $readMilliseconds = 0.0
        $tabsFound = 0
        $nodesVisited = 0
        if ($inventory.Report.running) {
            $readMilliseconds = $inventory.Report.readMilliseconds
            $tabsFound = $inventory.Report.totalTabs
            $nodesVisited = $inventory.Report.totalNodesVisited
        }
        $browserCpuMilliseconds = [math]::Round($usageAfterRead.cpuMilliseconds - $usageBeforeRead.cpuMilliseconds, 1)
        $readRecords += [ordered]@{
            read = $readNumber
            readMilliseconds = $readMilliseconds
            tabsFound = $tabsFound
            nodesVisited = $nodesVisited
            browserCpuMillisecondsDuringRead = $browserCpuMilliseconds
            workingSetChangeMegabytes = [math]::Round(($usageAfterRead.workingSetBytes - $usageBeforeRead.workingSetBytes) / 1MB, 2)
        }
        $walkMillisecondsList += [double]$readMilliseconds
        $cpuMillisecondsList += [double]$browserCpuMilliseconds
        $remainingMilliseconds = $repeatedReadIntervalMilliseconds - ($readingStopwatch.Elapsed.TotalMilliseconds - $readStartMilliseconds)
        if ($remainingMilliseconds -gt 0) { Start-Sleep -Milliseconds ([int]$remainingMilliseconds) }
    }
    $usageAtEnd = Get-BrowserProcessUsage -Experiment $Experiment -ProcessName $BrowserDefinition.ProcessName
    $readingSeconds = $readingStopwatch.Elapsed.TotalSeconds
    $costFacts.reads = $readRecords
    $costFacts.readsSummary = [ordered]@{
        readCount = $repeatedReadCount
        intervalMilliseconds = $repeatedReadIntervalMilliseconds
        firstReadMilliseconds = $walkMillisecondsList[0]
        medianReadMilliseconds = Get-MedianValue -Values $walkMillisecondsList
        slowestReadMilliseconds = ($walkMillisecondsList | Measure-Object -Maximum).Maximum
        medianBrowserCpuMillisecondsPerRead = Get-MedianValue -Values $cpuMillisecondsList
        browserCpuPercentOfOneCoreWhileReading = [math]::Round((($usageAtEnd.cpuMilliseconds - $usageAtStart.cpuMilliseconds) / $readingSeconds) / 10, 2)
        workingSetMegabytesBefore = [math]::Round($usageAtStart.workingSetBytes / 1MB, 1)
        workingSetMegabytesAfter = [math]::Round($usageAtEnd.workingSetBytes / 1MB, 1)
        privateMegabytesBefore = [math]::Round($usageAtStart.privateBytes / 1MB, 1)
        privateMegabytesAfter = [math]::Round($usageAtEnd.privateBytes / 1MB, 1)
        note = 'Read times include PowerShell''s own overhead per UI Automation call, so a compiled provider would be faster; the browser CPU figures are the browser''s own.'
    }
    $costFacts.idleAfterReads = Measure-IdleUsage -Experiment $Experiment -ProcessName $BrowserDefinition.ProcessName
    if ($BrowserDefinition.IsChromium) {
        $costFacts.accessibilityModesAfterReads = Read-ChromiumAccessibilityModes -Experiment $Experiment -BrowserDefinition $BrowserDefinition -Moment ('after reading at ' + $TabTarget + ' tabs')
    }
    return $costFacts
}

function New-QueueingEventHandler {
    <# Builds a UI Automation event handler from an expression tree. It runs
       on UI Automation's own thread and only queues the source label, a
       timestamp and the event's arguments; the script reads the queue later.
       A script block cannot be used, because PowerShell cannot run one on a
       thread it does not own. #>
    param([type]$HandlerType, [type]$ArgumentsType, [string]$SourceLabel, [System.Collections.Concurrent.ConcurrentQueue[object]]$EventQueue)
    # Each call names its target to Expression.Call rather than looking it up through
    # reflection, which PowerShell's own logging treats as suspicious.
    $expressionType = [System.Linq.Expressions.Expression]
    $noTypeArguments = [type[]]@()
    $senderParameter = $expressionType::Parameter([object], 'sender')
    $argumentsParameter = $expressionType::Parameter($ArgumentsType, 'eventArguments')
    $timestampCall = $expressionType::Call([System.Diagnostics.Stopwatch], 'GetTimestamp', $noTypeArguments, [System.Linq.Expressions.Expression[]]@())
    $timestampExpression = $expressionType::Convert($timestampCall, [object])
    $labelExpression = $expressionType::Constant($SourceLabel, [object])
    $argumentsExpression = $expressionType::Convert($argumentsParameter, [object])
    $recordArray = $expressionType::NewArrayInit([object], [System.Linq.Expressions.Expression[]]@($labelExpression, $timestampExpression, $argumentsExpression))
    $recordExpression = $expressionType::Convert($recordArray, [object])
    $queueExpression = $expressionType::Constant($EventQueue, [System.Collections.Concurrent.ConcurrentQueue[object]])
    $enqueueExpression = $expressionType::Call($queueExpression, 'Enqueue', $noTypeArguments, [System.Linq.Expressions.Expression[]]@($recordExpression))
    $lambdaExpression = $expressionType::Lambda($HandlerType, $enqueueExpression, [System.Linq.Expressions.ParameterExpression[]]@($senderParameter, $argumentsParameter))
    return $lambdaExpression.Compile()
}

function Get-EventDetail {
    <# The kind of change only. A name change event carries the new title,
       which is never read. #>
    param([string]$EventKind, $EventArguments)
    switch ($EventKind) {
        'structure changed' { return [string]$EventArguments.StructureChangeType }
        'name changed' { return [string]$EventArguments.Property.ProgrammaticName }
        default { return [string]$EventArguments.EventId.ProgrammaticName }
    }
}

function Watch-TabStripEvents {
    param([hashtable]$Experiment, [hashtable]$BrowserDefinition)
    $inventory = Get-BrowserInventory -Experiment $Experiment -BrowserDefinition $BrowserDefinition
    $watchTargets = @()
    foreach ($windowReading in $inventory.Windows) {
        for ($stripIndex = 0; $stripIndex -lt $windowReading.TabStripElements.Count; $stripIndex++) {
            $watchTargets += @{ Element = $windowReading.TabStripElements[$stripIndex]; Label = ('window ' + $windowReading.Report.windowIndex + ' strip ' + $stripIndex) }
        }
    }
    if ($watchTargets.Count -eq 0) {
        return [ordered]@{ watched = $false; reason = 'no tab strip was found to watch' }
    }
    $instructionSummary = ''
    foreach ($eventInstruction in $eventInstructions) { $instructionSummary += ('  at ' + $eventInstruction.AtSecond + ' s: ' + $eventInstruction.Text + "`n") }
    Wait-ForAuthor -Experiment $Experiment -StepIdentifier ($BrowserDefinition.Name + ' ready for events') `
        -InstructionText ('Place this window beside ' + $BrowserDefinition.Name + ' so you can read both. For ' + $eventWatchSeconds + ' seconds after you press Enter, do the following in ' +
            $BrowserDefinition.Name + ' as each step appears here:' + "`n" + $instructionSummary) | Out-Null

    $eventQueue = [System.Collections.Concurrent.ConcurrentQueue[object]]::new()
    $watchStartTimestamp = [System.Diagnostics.Stopwatch]::GetTimestamp()
    $subscribedLabels = @()
    $instructionTimes = @()
    try {
        foreach ($watchTarget in $watchTargets) {
            $structureHandler = New-QueueingEventHandler -HandlerType ([System.Windows.Automation.StructureChangedEventHandler]) -ArgumentsType ([System.Windows.Automation.StructureChangedEventArgs]) -SourceLabel ($watchTarget.Label + '|structure changed') -EventQueue $eventQueue
            [System.Windows.Automation.Automation]::AddStructureChangedEventHandler($watchTarget.Element, [System.Windows.Automation.TreeScope]::Subtree, $structureHandler)
            $selectionHandler = New-QueueingEventHandler -HandlerType ([System.Windows.Automation.AutomationEventHandler]) -ArgumentsType ([System.Windows.Automation.AutomationEventArgs]) -SourceLabel ($watchTarget.Label + '|selection') -EventQueue $eventQueue
            [System.Windows.Automation.Automation]::AddAutomationEventHandler([System.Windows.Automation.SelectionItemPattern]::ElementSelectedEvent, $watchTarget.Element, [System.Windows.Automation.TreeScope]::Subtree, $selectionHandler)
            $nameHandler = New-QueueingEventHandler -HandlerType ([System.Windows.Automation.AutomationPropertyChangedEventHandler]) -ArgumentsType ([System.Windows.Automation.AutomationPropertyChangedEventArgs]) -SourceLabel ($watchTarget.Label + '|name changed') -EventQueue $eventQueue
            [System.Windows.Automation.Automation]::AddAutomationPropertyChangedEventHandler($watchTarget.Element, [System.Windows.Automation.TreeScope]::Subtree, $nameHandler, [System.Windows.Automation.AutomationProperty[]]@([System.Windows.Automation.AutomationElement]::NameProperty))
            $subscribedLabels += $watchTarget.Label
        }
        $watchStopwatch = [System.Diagnostics.Stopwatch]::StartNew()
        $nextInstructionIndex = 0
        while ($watchStopwatch.Elapsed.TotalSeconds -lt $eventWatchSeconds) {
            if ($nextInstructionIndex -lt $eventInstructions.Count -and $watchStopwatch.Elapsed.TotalSeconds -ge $eventInstructions[$nextInstructionIndex].AtSecond) {
                $dueInstruction = $eventInstructions[$nextInstructionIndex]
                Write-Host ('[' + $dueInstruction.AtSecond + ' s] ' + $dueInstruction.Text) -ForegroundColor Cyan
                $instructionTimes += [ordered]@{ secondsFromStart = [math]::Round(([System.Diagnostics.Stopwatch]::GetTimestamp() - $watchStartTimestamp) / [double][System.Diagnostics.Stopwatch]::Frequency, 2); instruction = $dueInstruction.Text }
                $nextInstructionIndex += 1
            }
            Start-Sleep -Milliseconds 200
        }
        Write-Host 'Time is up; thank you. You can stop now.' -ForegroundColor Cyan
    }
    finally {
        [System.Windows.Automation.Automation]::RemoveAllEventHandlers()
    }

    $eventRecords = @()
    $eventCounts = [ordered]@{}
    $queuedCount = 0
    $queuedRecord = $null
    while ($eventQueue.TryDequeue([ref]$queuedRecord)) {
        $queuedCount += 1
        $labelParts = ([string]$queuedRecord[0]).Split('|')
        $eventDetail = Get-EventDetail -EventKind $labelParts[1] -EventArguments $queuedRecord[2]
        $countKey = $labelParts[1] + ': ' + $eventDetail
        if ($null -eq $eventCounts[$countKey]) { $eventCounts[$countKey] = 1 } else { $eventCounts[$countKey] += 1 }
        if ($eventRecords.Count -lt $eventRecordLimit) {
            $eventRecords += [ordered]@{
                secondsFromStart = [math]::Round(([long]$queuedRecord[1] - $watchStartTimestamp) / [double][System.Diagnostics.Stopwatch]::Frequency, 3)
                tabStrip = $labelParts[0]
                kind = $labelParts[1]
                detail = $eventDetail
            }
        }
        $queuedRecord = $null
    }
    $stripsAfterwards = @()
    foreach ($watchTarget in $watchTargets) {
        $stripState = 'still available'
        try { $watchTarget.Element.Current.ControlType | Out-Null } catch { $stripState = 'no longer available' }
        $stripsAfterwards += [ordered]@{ tabStrip = $watchTarget.Label; state = $stripState }
    }
    return [ordered]@{
        watched = $true
        seconds = $eventWatchSeconds
        subscribedTabStrips = $subscribedLabels
        subscriptions = 'on each tab strip and its descendants: structure changed, element selected, and Name property changed'
        instructionTimes = $instructionTimes
        eventCount = $queuedCount
        eventCountsByKind = $eventCounts
        eventsRecorded = $eventRecords
        eventRecordLimit = $eventRecordLimit
        tabStripsAfterwards = $stripsAfterwards
    }
}

function Get-KeyboardFocusFacts {
    <# Only the process of the element holding keyboard focus. In a browser
       that element is usually inside the page, so no step is taken from it,
       up or down: the walk would enter page content. Which window is in
       front comes from the window's state and the author's answer. #>
    param([int[]]$ProcessIdentifiers)
    $focusedElement = [System.Windows.Automation.AutomationElement]::FocusedElement
    return [ordered]@{ browserHasKeyboardFocus = $ProcessIdentifiers -contains $focusedElement.Current.ProcessId }
}

function Select-BackgroundTabTarget {
    <# The first window in the wanted state with a tab that is not selected. #>
    param($Inventory, [bool]$WantMinimised)
    foreach ($windowReading in $Inventory.Windows) {
        $isMinimised = $windowReading.VisualState -eq 'Minimized'
        if ($isMinimised -ne $WantMinimised) { continue }
        for ($tabIndex = 0; $tabIndex -lt $windowReading.TabFacts.Count; $tabIndex++) {
            if ($windowReading.TabFacts[$tabIndex].isSelected -eq $false) {
                return @{ WindowReading = $windowReading; TabElement = $windowReading.TabElements[$tabIndex]; TabIndex = $tabIndex }
            }
        }
    }
    return $null
}

function Invoke-TabSelection {
    <# Selects a background tab through SelectionItemPattern, or failing that
       InvokePattern, and records what the browser did. If it did not come to
       the front, the window is restored and given focus, as tfii would. #>
    param([hashtable]$Experiment, [hashtable]$BrowserDefinition, $Inventory, [bool]$WantMinimised)
    $selectionTarget = Select-BackgroundTabTarget -Inventory $Inventory -WantMinimised $WantMinimised
    if ($null -eq $selectionTarget) {
        return [ordered]@{ tried = $false; reason = 'no window in that state with a tab that was not selected' }
    }
    $windowElement = $selectionTarget.WindowReading.WindowElement
    $selectionFacts = [ordered]@{
        tried = $true
        windowIndex = $selectionTarget.WindowReading.Report.windowIndex
        tabIndex = $selectionTarget.TabIndex
        windowVisualStateBefore = $selectionTarget.WindowReading.VisualState
        focusBefore = Get-KeyboardFocusFacts -ProcessIdentifiers $Inventory.ProcessIdentifiers
    }
    $selectionItemPattern = Get-PatternIfSupported -AutomationElement $selectionTarget.TabElement -AutomationPattern ([System.Windows.Automation.SelectionItemPattern]::Pattern)
    $invokePattern = Get-PatternIfSupported -AutomationElement $selectionTarget.TabElement -AutomationPattern ([System.Windows.Automation.InvokePattern]::Pattern)
    if ($null -ne $selectionItemPattern) {
        $selectionFacts.method = 'SelectionItemPattern.Select'
        $selectionItemPattern.Select()
    }
    elseif ($null -ne $invokePattern) {
        $selectionFacts.method = 'InvokePattern.Invoke'
        $invokePattern.Invoke()
    }
    else {
        $selectionFacts.method = 'neither pattern is supported'
        return $selectionFacts
    }
    Start-Sleep -Milliseconds $focusSettleMilliseconds
    if ($null -ne $selectionItemPattern) { $selectionFacts.tabSelectedAfter = $selectionItemPattern.Current.IsSelected }
    $windowPattern = Get-PatternIfSupported -AutomationElement $windowElement -AutomationPattern ([System.Windows.Automation.WindowPattern]::Pattern)
    if ($null -ne $windowPattern) { $selectionFacts.windowVisualStateAfter = [string]$windowPattern.Current.WindowVisualState }
    $selectionFacts.focusAfter = Get-KeyboardFocusFacts -ProcessIdentifiers $Inventory.ProcessIdentifiers
    $selectionFacts.authorSawTabInFront = Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier ($BrowserDefinition.Name + ' in front after selection, minimised ' + $WantMinimised) -DefaultAnswer $false `
        -Explanation ('Look at ' + $BrowserDefinition.Name + ', then click this PowerShell window''s title bar to answer here (a click inside the window can pause the kit).') `
        -QuestionText ('Did ' + $BrowserDefinition.Name + ' come to the front, showing a tab that was not showing before?')
    if (-not $selectionFacts.authorSawTabInFront) {
        if ($null -ne $windowPattern -and [string]$windowPattern.Current.WindowVisualState -eq 'Minimized') {
            $windowPattern.SetWindowVisualState([System.Windows.Automation.WindowVisualState]::Normal)
            $selectionFacts.restoredFromMinimised = $true
        }
        $windowElement.SetFocus()
        Start-Sleep -Milliseconds $focusSettleMilliseconds
        $selectionFacts.focusAfterRaise = Get-KeyboardFocusFacts -ProcessIdentifiers $Inventory.ProcessIdentifiers
        $selectionFacts.authorSawTabInFrontAfterRaise = Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier ($BrowserDefinition.Name + ' in front after raise, minimised ' + $WantMinimised) -DefaultAnswer $false `
            -Explanation ('Look at ' + $BrowserDefinition.Name + ', then click this PowerShell window''s title bar to answer here.') `
            -QuestionText ('After the kit raised the window, was ' + $BrowserDefinition.Name + ' in front, showing that tab?')
    }
    return $selectionFacts
}

function Test-TabSelectionFocus {
    param([hashtable]$Experiment, [hashtable]$BrowserDefinition)
    $focusFacts = [ordered]@{}
    Wait-ForAuthor -Experiment $Experiment -StepIdentifier ($BrowserDefinition.Name + ' ready for focus, background window') `
        -InstructionText ('Make sure ' + $BrowserDefinition.Name + ' has a window, not minimised, with at least two tabs. Then click the title bar of this PowerShell window so it is in front (a click inside the window can pause the kit), and press Enter.') | Out-Null
    $backgroundInventory = Get-BrowserInventory -Experiment $Experiment -BrowserDefinition $BrowserDefinition
    $focusFacts.backgroundWindow = Invoke-RecordedStep -Experiment $Experiment -StepName ('select a background tab in ' + $BrowserDefinition.Name) -StepScript { Invoke-TabSelection -Experiment $Experiment -BrowserDefinition $BrowserDefinition -Inventory $backgroundInventory -WantMinimised $false }
    Wait-ForAuthor -Experiment $Experiment -StepIdentifier ($BrowserDefinition.Name + ' ready for focus, minimised window') `
        -InstructionText ('Now minimise a ' + $BrowserDefinition.Name + ' window that has at least two tabs. Then click the title bar of this PowerShell window and press Enter.') | Out-Null
    $minimisedInventory = Get-BrowserInventory -Experiment $Experiment -BrowserDefinition $BrowserDefinition
    $focusFacts.minimisedWindow = Invoke-RecordedStep -Experiment $Experiment -StepName ('select a tab in a minimised ' + $BrowserDefinition.Name + ' window') -StepScript { Invoke-TabSelection -Experiment $Experiment -BrowserDefinition $BrowserDefinition -Inventory $minimisedInventory -WantMinimised $true }
    return $focusFacts
}

function Get-RunningBrowserNames {
    param([hashtable]$Experiment)
    $runningNames = @()
    foreach ($browserDefinition in $browserDefinitions) {
        if (@(Get-BrowserProcesses -Experiment $Experiment -ProcessName $browserDefinition.ProcessName).Count -gt 0) { $runningNames += $browserDefinition.Name }
    }
    return , $runningNames
}

function Invoke-BrowserExperiment {
    <# Every part of the experiment for one browser, each part asked first. #>
    param([hashtable]$Experiment, [hashtable]$BrowserDefinition)
    $browserFindings = [ordered]@{}
    Write-Host ''
    Write-Host ('Reading ' + $BrowserDefinition.Name + '.') -ForegroundColor Green
    $firstInventory = Invoke-RecordedStep -Experiment $Experiment -StepName ('read every ' + $BrowserDefinition.Name + ' window and tab') -StepScript { Get-BrowserInventory -Experiment $Experiment -BrowserDefinition $BrowserDefinition }
    if ($null -ne $firstInventory -and $firstInventory -is [hashtable]) {
        $browserFindings.windowsAndTabs = $firstInventory.Report
        Write-Host ('  Found ' + $firstInventory.Report.topLevelWindowCount + ' windows and ' + $firstInventory.Report.totalTabs + ' tabs.')
    }
    else {
        $browserFindings.windowsAndTabs = $firstInventory
    }
    if ($BrowserDefinition.IsChromium) {
        # Asked here as well as after each cost round, so the answer exists
        # even when the cost measurement is declined.
        $browserFindings.accessibilityModesAfterFirstRead = Read-ChromiumAccessibilityModes -Experiment $Experiment -BrowserDefinition $BrowserDefinition -Moment 'after the first full read'
    }
    $browserFindings.windowCountByAuthor = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier ($BrowserDefinition.Name + ' window count by author') `
        -QuestionText ('How many ' + $BrowserDefinition.Name + ' windows do you have open, across all desktops, including minimised and ' + $BrowserDefinition.PrivateWindowName + 's? And which of them, if any, is private, on another desktop or full screen?')

    $measureCost = Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier ($BrowserDefinition.Name + ' measure cost') -DefaultAnswer $true `
        -Explanation ('Cost measurement: at about 10 tabs and then about 100 tabs, the kit measures ' + $BrowserDefinition.Name + '''s CPU and memory while idle, during 20 reads one second apart, and idle again. About two minutes for each, plus setting up the tabs.') `
        -QuestionText ('Measure the cost in ' + $BrowserDefinition.Name + '?')
    if ($measureCost) {
        $browserFindings.costAt10Tabs = Invoke-RecordedStep -Experiment $Experiment -StepName ('cost in ' + $BrowserDefinition.Name + ' at 10 tabs') -StepScript { Measure-ReadingCost -Experiment $Experiment -BrowserDefinition $BrowserDefinition -TabTarget 10 }
        $browserFindings.costAt100Tabs = Invoke-RecordedStep -Experiment $Experiment -StepName ('cost in ' + $BrowserDefinition.Name + ' at 100 tabs') -StepScript { Measure-ReadingCost -Experiment $Experiment -BrowserDefinition $BrowserDefinition -TabTarget 100 }
    }
    else {
        $browserFindings.cost = [ordered]@{ measured = $false; reason = 'not chosen' }
    }

    $watchEvents = Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier ($BrowserDefinition.Name + ' watch events') -DefaultAnswer $true `
        -Explanation ('Events: for ' + $eventWatchSeconds + ' seconds the kit listens to the tab strips while you open, switch, navigate, drag and close tabs. Only event types and times are kept.') `
        -QuestionText ('Watch tab events in ' + $BrowserDefinition.Name + '?')
    if ($watchEvents) {
        $browserFindings.events = Invoke-RecordedStep -Experiment $Experiment -StepName ('watch tab strip events in ' + $BrowserDefinition.Name) -StepScript { Watch-TabStripEvents -Experiment $Experiment -BrowserDefinition $BrowserDefinition }
    }
    else {
        $browserFindings.events = [ordered]@{ watched = $false; reason = 'not chosen' }
    }

    $testFocus = Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier ('opt in: ' + $BrowserDefinition.Name + ' focus test') -DefaultAnswer $false `
        -Explanation ('Optional active test. A yes lets the kit select a tab that is not showing, first in an open ' + $BrowserDefinition.Name + ' window and then in a minimised one, ' +
            'and see whether the browser comes to the front with it. If it does not, the kit restores the window and gives it focus. This changes which tab is showing, and nothing else.') `
        -QuestionText ('Run the focus test in ' + $BrowserDefinition.Name + '?')
    if ($testFocus) {
        $browserFindings.focus = Invoke-RecordedStep -Experiment $Experiment -StepName ('focus test in ' + $BrowserDefinition.Name) -StepScript { Test-TabSelectionFocus -Experiment $Experiment -BrowserDefinition $BrowserDefinition }
    }
    else {
        $browserFindings.focus = [ordered]@{ tested = $false; reason = 'not chosen' }
    }
    return $browserFindings
}

Write-Host ''
Write-Host 'tfii experiment 17: browser tabs through UI Automation' -ForegroundColor Green
Write-Host 'This reads the browsers'' windows and tab strips, never page content, and changes nothing.'
Write-Host 'It asks before every part, and takes from a few minutes to about half an hour for each browser.'
if ($IncludeTitles) {
    Write-Host 'You chose -IncludeTitles: tab and window titles will be recorded in full. Read the results before sending them.' -ForegroundColor Yellow
}

$isStandalone = $null -eq $ExperimentSession
if ($isStandalone) { $ExperimentSession = New-ExperimentSession }
$experiment = Start-ExperimentRecord -ExperimentSession $ExperimentSession -ScriptName 'Invoke-Experiment17BrowserTabs.ps1' -ResultFileName 'experiment-17-browser-tabs.json'

$findings = [ordered]@{
    titlesIncludedInFull = [bool]$IncludeTitles
    languageMode = [string]$ExecutionContext.SessionState.LanguageMode
    userInterfaceCulture = (Get-UICulture).Name
    bounds = [ordered]@{
        walkDepthLimit = $walkDepthLimit; walkNodeLimit = $walkNodeLimit; windowsPerBrowserLimit = $windowsPerBrowserLimit
        repeatedReadCount = $repeatedReadCount; eventWatchSeconds = $eventWatchSeconds; eventRecordLimit = $eventRecordLimit
    }
}

if ($findings.languageMode -ne 'FullLanguage') {
    # UI Automation needs .NET types that ConstrainedLanguage mode refuses.
    # The load is still tried, so the refusal itself is recorded.
    $findings.uiAutomation = Invoke-RecordedStep -Experiment $experiment -StepName 'load UI Automation in this language mode' -StepScript { Add-Type -AssemblyName UIAutomationClient; 'loaded' }
    $findings.skippedReason = 'PowerShell is in ' + $findings.languageMode + ' mode, so UI Automation cannot be used from a script; this is a finding for experiment 15 as well.'
}
else {
    Wait-ForAuthor -Experiment $experiment -StepIdentifier 'browser setup' -InstructionText (
        'Before the readings start, set up each browser you use, Edge first, then Chrome, then Firefox; any you do not use can stay closed. In each:' + "`n" +
        '  - one ordinary window with a few tabs' + "`n" +
        '  - one window minimised' + "`n" +
        '  - one private window (InPrivate in Edge, Incognito in Chrome, Private Window in Firefox)' + "`n" +
        '  - if you use virtual desktops, one window on another desktop (Win+Tab, New desktop, then drag a window there)' + "`n" +
        '  - optionally one window in full screen (F11)') | Out-Null
    $runningBrowserNames = Get-RunningBrowserNames -Experiment $experiment
    $findings.browsersRunning = $runningBrowserNames
    Write-Host ('Browsers running: ' + ($runningBrowserNames -join ', '))

    $accessibilityModesBefore = [ordered]@{}
    $idleBeforeAnyReading = [ordered]@{}
    foreach ($browserDefinition in $browserDefinitions) {
        if ($runningBrowserNames -notcontains $browserDefinition.Name) { continue }
        if ($browserDefinition.IsChromium) {
            $accessibilityModesBefore[$browserDefinition.Name] = Read-ChromiumAccessibilityModes -Experiment $experiment -BrowserDefinition $browserDefinition -Moment 'before any reading'
        }
        Write-Host ('Measuring ' + $browserDefinition.Name + ' idle for ' + $idleSampleSeconds + ' seconds before anything is read; please leave the computer alone.')
        $idleBeforeAnyReading[$browserDefinition.Name] = Invoke-RecordedStep -Experiment $experiment -StepName ($browserDefinition.Name + ' idle before any reading') -StepScript { Measure-IdleUsage -Experiment $experiment -ProcessName $browserDefinition.ProcessName }
    }
    $findings.accessibilityModesBeforeAnyReading = $accessibilityModesBefore
    $findings.idleBeforeAnyReading = $idleBeforeAnyReading

    $findings.uiAutomation = Invoke-RecordedStep -Experiment $experiment -StepName 'load UI Automation' -StepScript {
        Add-Type -AssemblyName UIAutomationClient
        Add-Type -AssemblyName UIAutomationTypes
        'loaded'
    }
    if ($findings.uiAutomation -eq 'loaded') {
        $browserFindings = [ordered]@{}
        foreach ($browserDefinition in $browserDefinitions) {
            if ($runningBrowserNames -notcontains $browserDefinition.Name) {
                $browserFindings[$browserDefinition.Name] = [ordered]@{ running = $false }
                continue
            }
            $browserFindings[$browserDefinition.Name] = Invoke-RecordedStep -Experiment $experiment -StepName ($browserDefinition.Name + ' experiment') -StepScript { Invoke-BrowserExperiment -Experiment $experiment -BrowserDefinition $browserDefinition }
        }
        $findings.browsers = $browserFindings
    }
}

Read-AuthorAnswer -Experiment $experiment -QuestionIdentifier 'endpoint security during experiment 17' `
    -QuestionText 'Did endpoint security or Windows show any notice, warning or block while experiment 17 ran? If so, say which product and what it said in general terms; otherwise type none.' | Out-Null

Save-ExperimentRecord -Experiment $experiment -Findings $findings
if ($isStandalone) { Complete-ExperimentSession -ExperimentSession $ExperimentSession }

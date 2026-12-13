// The changes between the Things last sent and the Things now, and the
// division of a snapshot or a list of changes into messages that each stay
// within the schema's list bounds and within one native message (WD14:
// 1 MiB each way), less room for what the native host adds.

import { bridgeValues } from "./generated/bridge-values.js";
import type { LocalId, ProvidedThing, ProviderChange } from "./generated/protocol.js";
import { listMaximumItems, maximumMessageBytes } from "./generated/protocol.js";

function isWindow(thing: ProvidedThing): boolean {
  return thing.details.kind === bridgeValues.windowKind;
}

/**
 * The changes from `previous` to `current`, ordered so each parent exists
 * before a child names it and outlives its children: windows added, tabs
 * added, windows changed, tabs changed, tabs removed, windows removed.
 */
export function thingChanges(
  previous: ReadonlyMap<LocalId, ProvidedThing>,
  current: ReadonlyMap<LocalId, ProvidedThing>,
): ProviderChange[] {
  const added: ProvidedThing[] = [];
  const changed: ProvidedThing[] = [];
  for (const [localId, thing] of current) {
    const earlier = previous.get(localId);
    if (earlier === undefined) {
      added.push(thing);
    } else if (JSON.stringify(earlier) !== JSON.stringify(thing)) {
      changed.push(thing);
    }
  }
  const removed = [...previous.values()].filter((thing) => !current.has(thing.local_id));
  const windowsFirst = (things: readonly ProvidedThing[]): ProvidedThing[] => [
    ...things.filter(isWindow),
    ...things.filter((thing) => !isWindow(thing)),
  ];
  return [
    ...windowsFirst(added).map((thing): ProviderChange => ({ change: "added", thing })),
    ...windowsFirst(changed).map((thing): ProviderChange => ({ change: "changed", thing })),
    ...windowsFirst(removed)
      .reverse()
      .map((thing): ProviderChange => ({ change: "removed", local_id: thing.local_id })),
  ];
}

/**
 * Room kept in each message for the envelope around the list and for the
 * process id anchor the native host adds to each window.
 */
const envelopeAllowanceBytes = 4096;
const processIdAnchorAllowanceBytes = 32;

/** The most bytes one message's list may take. */
export const messageListBudgetBytes =
  Math.min(bridgeValues.maximumNativeMessageBytes, maximumMessageBytes) - envelopeAllowanceBytes;

const encoder = new TextEncoder();

function entryBytes(entry: ProvidedThing | ProviderChange): number {
  const windowAllowance =
    ("details" in entry && isWindow(entry)) || ("thing" in entry && isWindow(entry.thing))
      ? processIdAnchorAllowanceBytes
      : 0;
  // One more byte for the comma between entries.
  return encoder.encode(JSON.stringify(entry)).length + 1 + windowAllowance;
}

/**
 * Divides entries, in order, into groups of at most `maximumItems` whose
 * encoded size fits the budget. An entry is never larger than the budget,
 * because every string in it is bounded far below it.
 */
export function divideForMessages<Entry extends ProvidedThing | ProviderChange>(
  entries: readonly Entry[],
  maximumItems: number,
): Entry[][] {
  const groups: Entry[][] = [];
  let group: Entry[] = [];
  let groupBytes = 0;
  for (const entry of entries) {
    const bytes = entryBytes(entry);
    if (group.length === maximumItems || (group.length > 0 && groupBytes + bytes > messageListBudgetBytes)) {
      groups.push(group);
      group = [];
      groupBytes = 0;
    }
    group.push(entry);
    groupBytes += bytes;
  }
  groups.push(group);
  return groups;
}

export const snapshotPartMaximumThings = listMaximumItems.ProvidedThingList;
export const changesMessageMaximumChanges = listMaximumItems.ProviderChangeList;

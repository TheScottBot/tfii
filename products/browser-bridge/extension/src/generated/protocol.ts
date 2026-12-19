// Generated from shared/protocol/tfii-protocol.schema.json
// by products/browser-bridge/extension/scripts/generate.mjs. Do not edit it:
// regenerate it, as the generated drift check does.

/**
 * A JSON-RPC request id. Only integers are used, so every language reads them exactly.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "RequestId".
 */
export type RequestId = number;
/**
 * A provider session's epoch, unique among the sessions this daemon has accepted.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Epoch".
 */
export type Epoch = number;
/**
 * One part of a protocol version.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "VersionNumber".
 */
export type VersionNumber = number;
/**
 * An opaque Thing id: the provider id, the session epoch for session kinds, and the local id. Consumers never take it apart.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ThingId".
 */
export type ThingId = string;
/**
 * A provider's own id for a Thing, meaningful within its session, or across sessions for durable kinds.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "LocalId".
 */
export type LocalId = string;
/**
 * A provider's id, the same for every session of that provider.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ProviderId".
 */
export type ProviderId = string;
/**
 * A namespaced kind declared by its provider, such as macos.window. The core never interprets it.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Kind".
 */
export type Kind = string;
/**
 * What the user sees and searches first.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Title".
 */
export type Title = string;
/**
 * A name shown to the user.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "DisplayName".
 */
export type DisplayName = string;
/**
 * A label for one provider session, such as Firefox. Display only; untrusted.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "InstanceLabel".
 */
export type InstanceLabel = string;
/**
 * An application's bundle identifier, or on Windows its executable name.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "BundleIdentifier".
 */
export type BundleIdentifier = string;
/**
 * A protocol method name.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "MethodName".
 */
export type MethodName = string;
/**
 * A field name the query grammar accepts as a filter.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "FilterField".
 */
export type FilterField = string;
/**
 * A short human readable explanation. Never parsed.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Detail".
 */
export type Detail = string;
/**
 * The name a consumer gives itself, for diagnostics.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ClientName".
 */
export type ClientName = string;
/**
 * The user's raw search text. Only the daemon parses it.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Query".
 */
export type Query = string;
/**
 * The context line the daemon built for a result.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ContextLine".
 */
export type ContextLine = string;
/**
 * An opaque position in a listing.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Cursor".
 */
export type Cursor = string;
/**
 * The name of a metadata value, such as url or path.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "MetadataName".
 */
export type MetadataName = string;
/**
 * A metadata value.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "MetadataValue".
 */
export type MetadataValue = string;
/**
 * A system symbol name.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "SymbolName".
 */
export type SymbolName = string;
/**
 * A PNG image of at most 16 KiB, in base64.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ImageBase64".
 */
export type ImageBase64 = string;
/**
 * An operating system process id.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ProcessId".
 */
export type ProcessId = number;
/**
 * A platform window number or handle.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "WindowNumber".
 */
export type WindowNumber = number;
/**
 * A screen coordinate in points.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Coordinate".
 */
export type Coordinate = number;
/**
 * A width or height in points.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Extent".
 */
export type Extent = number;
/**
 * The most results a search returns.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "SearchLimit".
 */
export type SearchLimit = number;
/**
 * The most Things one list response holds.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ListLimit".
 */
export type ListLimit = number;
/**
 * The index of one part of a snapshot; part 0 starts a new snapshot.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "SnapshotPart".
 */
export type SnapshotPart = number;
/**
 * A change feed position, increasing by one per change.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Sequence".
 */
export type Sequence = number;
/**
 * A Thing's place among the Things with the same parent from the same provider session, lower first, such as a browser tab's index in its window. Gaps are allowed (protocol 0.3).
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Position".
 */
export type Position = number;
/**
 * A JSON-RPC error code.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ErrorCode".
 */
export type ErrorCode = number;
/**
 * What a connection is for.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Role".
 */
export type Role = "consumer" | "provider";
/**
 * Whether a kind's local ids survive a provider restart.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Continuity".
 */
export type Continuity = "session" | "durable";
/**
 * Where a consumer finds a Thing's icon.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Icon".
 */
export type Icon =
  | {
      source: "bundle";
      bundle_identifier: BundleIdentifier;
    }
  | {
      source: "symbol";
      symbol_name: SymbolName;
    }
  | {
      source: "image";
      png_base64: ImageBase64;
    };
/**
 * Why a Thing cannot be focused now.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "NotFocusableReason".
 */
export type NotFocusableReason = "permission_missing" | "provider_degraded" | "unsupported" | "other";
/**
 * Whether the provider can focus a Thing right now.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Focusability".
 */
export type Focusability =
  | {
      state: "focusable";
    }
  | {
      state: "not_focusable";
      reason: NotFocusableReason;
    };
/**
 * A Thing's metadata.
 *
 * @maxItems 32
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "MetadataList".
 */
export type MetadataList = MetadataEntry[];
/**
 * Things in one message.
 *
 * @maxItems 1000
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ThingList".
 */
export type ThingList = Thing[];
/**
 * A provider's Things in one message.
 *
 * @maxItems 1000
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ProvidedThingList".
 */
export type ProvidedThingList = ProvidedThing[];
/**
 * Why a provider is degraded.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "DegradedReason".
 */
export type DegradedReason = "permission_missing" | "api_unavailable" | "internal_error" | "other";
/**
 * A provider session's own report of its health.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ProviderStatus".
 */
export type ProviderStatus =
  | {
      state: "healthy";
    }
  | {
      state: "degraded";
      reason: DegradedReason;
      detail?: Detail;
    };
/**
 * Why a focus attempt failed.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "FocusFailure".
 */
export type FocusFailure =
  | "timed_out"
  | "application_not_activated"
  | "foreground_refused"
  | "elevated_target"
  | "permission_missing"
  | "provider_unavailable"
  | "other";
/**
 * The result of a focus, passed to the consumer exactly as the provider reported it.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "FocusOutcome".
 */
export type FocusOutcome =
  | {
      result: "focused";
    }
  | {
      result: "not_found";
    }
  | {
      result: "failed";
      reason: FocusFailure;
      detail?: Detail;
    };
/**
 * Search results, best first.
 *
 * @maxItems 200
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "SearchResultList".
 */
export type SearchResultList = SearchResult[];
/**
 * The live sessions of one provider id.
 *
 * @maxItems 16
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "SessionSummaryList".
 */
export type SessionSummaryList = SessionSummary[];
/**
 * Every enabled provider id, including those with no live session, whose session list is then empty.
 *
 * @maxItems 64
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ProviderSummaryList".
 */
export type ProviderSummaryList = ProviderSummary[];
/**
 * Kinds offered.
 *
 * @maxItems 256
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "KindDeclarationList".
 */
export type KindDeclarationList = KindDeclaration[];
/**
 * Methods a role may call.
 *
 * @maxItems 32
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "MethodNameList".
 */
export type MethodNameList = MethodName[];
/**
 * Filter fields the query grammar accepts.
 *
 * @maxItems 16
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "FilterFieldList".
 */
export type FilterFieldList = FilterField[];
/**
 * The first message on every connection.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "HelloParams".
 */
export type HelloParams =
  | {
      role: "consumer";
      protocol: ProtocolVersion;
      client_name: ClientName;
    }
  | {
      role: "provider";
      protocol: ProtocolVersion;
      provider_id: ProviderId;
      display_name: DisplayName;
      instance_label: InstanceLabel;
      kinds: KindDeclarationList;
      can_focus: boolean;
    };
/**
 * What the daemon granted the connection.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "SessionGrant".
 */
export type SessionGrant =
  | {
      role: "consumer";
    }
  | {
      role: "provider";
      epoch: Epoch;
    };
/**
 * One change a provider reports.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ProviderChange".
 */
export type ProviderChange =
  | {
      change: "added";
      thing: ProvidedThing;
    }
  | {
      change: "changed";
      thing: ProvidedThing;
    }
  | {
      change: "removed";
      local_id: LocalId;
    };
/**
 * Changes in one message.
 *
 * @maxItems 1000
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ProviderChangeList".
 */
export type ProviderChangeList = ProviderChange[];
/**
 * One entry in a subscriber's change feed. A subscription starts with a snapshot, in parts.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "FeedChange".
 */
export type FeedChange =
  | {
      change: "snapshot";
      part: SnapshotPart;
      last: boolean;
      things: ThingList;
    }
  | {
      change: "added";
      thing: Thing;
    }
  | {
      change: "changed";
      thing: Thing;
    }
  | {
      change: "removed";
      id: ThingId;
    };
/**
 * Why the daemon refused a request.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "RefusalReason".
 */
export type RefusalReason =
  | "unsupported_version"
  | "hello_required"
  | "role_not_permitted"
  | "provider_not_enabled"
  | "too_many_sessions"
  | "not_found"
  | "invalid_query"
  | "oversized"
  | "internal_error";
/**
 * A call that expects a response.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Request".
 */
export type Request =
  | {
      jsonrpc: "2.0";
      id: RequestId;
      method: "hello";
      params: HelloParams;
    }
  | {
      jsonrpc: "2.0";
      id: RequestId;
      method: "things.list";
      params: ThingsListParams;
    }
  | {
      jsonrpc: "2.0";
      id: RequestId;
      method: "things.search";
      params: ThingsSearchParams;
    }
  | {
      jsonrpc: "2.0";
      id: RequestId;
      method: "things.get";
      params: ThingsGetParams;
    }
  | {
      jsonrpc: "2.0";
      id: RequestId;
      method: "things.focus";
      params: ThingsFocusParams;
    }
  | {
      jsonrpc: "2.0";
      id: RequestId;
      method: "providers.list";
      params: EmptyParams;
    }
  | {
      jsonrpc: "2.0";
      id: RequestId;
      method: "changes.subscribe";
      params: ChangesSubscribeParams;
    }
  | {
      jsonrpc: "2.0";
      id: RequestId;
      method: "provider.focus";
      params: ProviderFocusParams;
    };
/**
 * A message that expects no response.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Notification".
 */
export type Notification =
  | {
      jsonrpc: "2.0";
      method: "provider.snapshot";
      params: ProviderSnapshotParams;
    }
  | {
      jsonrpc: "2.0";
      method: "provider.changes";
      params: ProviderChangesParams;
    }
  | {
      jsonrpc: "2.0";
      method: "provider.status";
      params: ProviderStatusParams;
    }
  | {
      jsonrpc: "2.0";
      method: "changes.event";
      params: ChangesEventParams;
    }
  | {
      jsonrpc: "2.0";
      method: "goodbye";
      params: EmptyParams;
    };
/**
 * A successful result. It names the method it answers, so a response decodes without knowing the request.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ResultBody".
 */
export type ResultBody =
  | {
      method: "hello";
      protocol: ProtocolVersion;
      session: SessionGrant;
      operations: MethodNameList;
      filter_fields: FilterFieldList;
      kinds: KindDeclarationList;
    }
  | {
      method: "things.list";
      things: ThingList;
      next_cursor?: Cursor;
    }
  | {
      method: "things.search";
      results: SearchResultList;
    }
  | {
      method: "things.get";
      thing: Thing;
    }
  | {
      method: "things.focus";
      outcome: FocusOutcome;
    }
  | {
      method: "providers.list";
      providers: ProviderSummaryList;
    }
  | {
      method: "changes.subscribe";
    }
  | {
      method: "provider.focus";
      outcome: FocusOutcome;
    };
/**
 * The answer to a request. The id is null only when the request's id could not be read.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Response".
 */
export type Response = Success | Failure;
/**
 * A request id, or null when the request's id could not be read.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "NullableRequestId".
 */
export type NullableRequestId = RequestId | null;
/**
 * A name an alias rule gives a Thing. Aliases are applied in the daemon and do not travel on the wire yet; the bound lives here so the registry and search share it.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "AliasName".
 */
export type AliasName = string;
/**
 * The alias names one Thing holds.
 *
 * @maxItems 32
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "AliasNameList".
 */
export type AliasNameList = AliasName[];

/**
 * JSON-RPC 2.0, one message per line (WD4). The single source of every message and type (section 3). Provisional until frozen at WE5. Bounds are Appendix A values, accepted by the author on 12 December 2026.
 */
export interface TfiiProtocolDefinitions {
  RequestId?: RequestId;
  Epoch?: Epoch;
  VersionNumber?: VersionNumber;
  ThingId?: ThingId;
  LocalId?: LocalId;
  ProviderId?: ProviderId;
  Kind?: Kind;
  Title?: Title;
  DisplayName?: DisplayName;
  InstanceLabel?: InstanceLabel;
  BundleIdentifier?: BundleIdentifier;
  MethodName?: MethodName;
  FilterField?: FilterField;
  Detail?: Detail;
  ClientName?: ClientName;
  Query?: Query;
  ContextLine?: ContextLine;
  Cursor?: Cursor;
  MetadataName?: MetadataName;
  MetadataValue?: MetadataValue;
  SymbolName?: SymbolName;
  ImageBase64?: ImageBase64;
  ProcessId?: ProcessId;
  WindowNumber?: WindowNumber;
  Coordinate?: Coordinate;
  Extent?: Extent;
  SearchLimit?: SearchLimit;
  ListLimit?: ListLimit;
  SnapshotPart?: SnapshotPart;
  Sequence?: Sequence;
  Position?: Position;
  ErrorCode?: ErrorCode;
  ProtocolVersion?: ProtocolVersion;
  Role?: Role;
  Continuity?: Continuity;
  KindDeclaration?: KindDeclaration;
  Application?: Application;
  MetadataEntry?: MetadataEntry;
  Icon?: Icon;
  NotFocusableReason?: NotFocusableReason;
  Focusability?: Focusability;
  Bounds?: Bounds;
  Anchors?: Anchors;
  MetadataList?: MetadataList;
  ThingDetails?: ThingDetails;
  ProvidedThing?: ProvidedThing;
  Thing?: Thing;
  ThingList?: ThingList;
  ProvidedThingList?: ProvidedThingList;
  DegradedReason?: DegradedReason;
  ProviderStatus?: ProviderStatus;
  FocusFailure?: FocusFailure;
  FocusOutcome?: FocusOutcome;
  SearchResult?: SearchResult;
  SearchResultList?: SearchResultList;
  SessionSummary?: SessionSummary;
  SessionSummaryList?: SessionSummaryList;
  ProviderSummary?: ProviderSummary;
  ProviderSummaryList?: ProviderSummaryList;
  KindDeclarationList?: KindDeclarationList;
  MethodNameList?: MethodNameList;
  FilterFieldList?: FilterFieldList;
  HelloParams?: HelloParams;
  SessionGrant?: SessionGrant;
  ProviderChange?: ProviderChange;
  ProviderChangeList?: ProviderChangeList;
  FeedChange?: FeedChange;
  RefusalReason?: RefusalReason;
  ErrorData?: ErrorData;
  ErrorObject?: ErrorObject;
  Request?: Request;
  Notification?: Notification;
  ResultBody?: ResultBody;
  Response?: Response;
  NullableRequestId?: NullableRequestId;
  ThingsListParams?: ThingsListParams;
  ThingsSearchParams?: ThingsSearchParams;
  ThingsGetParams?: ThingsGetParams;
  ThingsFocusParams?: ThingsFocusParams;
  EmptyParams?: EmptyParams;
  ChangesSubscribeParams?: ChangesSubscribeParams;
  ProviderFocusParams?: ProviderFocusParams;
  ProviderSnapshotParams?: ProviderSnapshotParams;
  ProviderChangesParams?: ProviderChangesParams;
  ProviderStatusParams?: ProviderStatusParams;
  ChangesEventParams?: ChangesEventParams;
  AliasName?: AliasName;
  AliasNameList?: AliasNameList;
}
/**
 * A protocol version. Peers with different majors cannot talk; with the same major they use the lower minor.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ProtocolVersion".
 */
export interface ProtocolVersion {
  major: VersionNumber;
  minor: VersionNumber;
}
/**
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "KindDeclaration".
 */
export interface KindDeclaration {
  kind: Kind;
  continuity: Continuity;
  /**
   * How people see the kind in context lines, for example Browser tab. Absent means search shows the kind's last dotted part.
   */
  display_name?: string;
}
/**
 * The application that owns a Thing.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Application".
 */
export interface Application {
  bundle_identifier: BundleIdentifier;
  display_name: DisplayName;
}
/**
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "MetadataEntry".
 */
export interface MetadataEntry {
  name: MetadataName;
  value: MetadataValue;
  searchable: boolean;
}
/**
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Bounds".
 */
export interface Bounds {
  x: Coordinate;
  y: Coordinate;
  width: Extent;
  height: Extent;
}
/**
 * Facts the associator may use to link a Thing with another provider's Thing.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Anchors".
 */
export interface Anchors {
  process_id?: ProcessId;
  window_number?: WindowNumber;
  window_title?: Title;
  bounds?: Bounds;
}
/**
 * Everything a provider says about a Thing, shared by the provider's and the daemon's views of it.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ThingDetails".
 */
export interface ThingDetails {
  title: Title;
  kind: Kind;
  application: Application;
  focusable: Focusability;
  metadata?: MetadataList;
  icon?: Icon;
  anchors?: Anchors;
  position?: Position;
}
/**
 * A Thing as its provider reports it.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ProvidedThing".
 */
export interface ProvidedThing {
  local_id: LocalId;
  parent_local_id?: LocalId;
  details: ThingDetails;
}
/**
 * A Thing as the daemon hands it to consumers.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "Thing".
 */
export interface Thing {
  id: ThingId;
  provider: ProviderId;
  parent?: ThingId;
  details: ThingDetails;
}
/**
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "SearchResult".
 */
export interface SearchResult {
  thing: Thing;
  context: ContextLine;
}
/**
 * One live provider session. On Windows its process id is the provider's process as the daemon read it from the pipe when the session connected (protocol 0.2, WD23), so a consumer can lend the foreground to it alone. The process id is left out on macOS, and for a consumer that negotiated protocol 0.1.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "SessionSummary".
 */
export interface SessionSummary {
  instance_label: InstanceLabel;
  status: ProviderStatus;
  process_id?: ProcessId;
}
/**
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ProviderSummary".
 */
export interface ProviderSummary {
  provider_id: ProviderId;
  display_name: DisplayName;
  sessions: SessionSummaryList;
}
/**
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ErrorData".
 */
export interface ErrorData {
  reason: RefusalReason;
}
/**
 * A JSON-RPC error.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ErrorObject".
 */
export interface ErrorObject {
  code: ErrorCode;
  message: Detail;
  data?: ErrorData;
}
/**
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ThingsListParams".
 */
export interface ThingsListParams {
  limit: ListLimit;
  cursor?: Cursor;
}
/**
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ThingsSearchParams".
 */
export interface ThingsSearchParams {
  query: Query;
  limit: SearchLimit;
}
/**
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ThingsGetParams".
 */
export interface ThingsGetParams {
  id: ThingId;
}
/**
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ThingsFocusParams".
 */
export interface ThingsFocusParams {
  id: ThingId;
}
/**
 * Parameters for a method that takes none.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "EmptyParams".
 */
export interface EmptyParams {}
/**
 * Parameters of a change subscription. A query in the search grammar limits the feed to the Things it matches; without one the feed carries every Thing. Only the daemon parses it.
 *
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ChangesSubscribeParams".
 */
export interface ChangesSubscribeParams {
  query?: Query;
}
/**
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ProviderFocusParams".
 */
export interface ProviderFocusParams {
  local_id: LocalId;
}
/**
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ProviderSnapshotParams".
 */
export interface ProviderSnapshotParams {
  part: SnapshotPart;
  last: boolean;
  things: ProvidedThingList;
}
/**
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ProviderChangesParams".
 */
export interface ProviderChangesParams {
  changes: ProviderChangeList;
}
/**
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ProviderStatusParams".
 */
export interface ProviderStatusParams {
  status: ProviderStatus;
}
/**
 * This interface was referenced by `TfiiProtocolDefinitions`'s JSON-Schema
 * via the `definition` "ChangesEventParams".
 */
export interface ChangesEventParams {
  sequence: Sequence;
  change: FeedChange;
}
export interface Success {
  jsonrpc: "2.0";
  id: RequestId;
  result: ResultBody;
}
export interface Failure {
  jsonrpc: "2.0";
  id: NullableRequestId;
  error: ErrorObject;
}

/** The protocol version this build speaks. */
export const protocolVersion = {
  "major": 0,
  "minor": 3
} as const;

/** The longest message in bytes, not counting its line feed. */
export const maximumMessageBytes = 4194304 as const;

/** Each bounded string's length bounds in Unicode code points, by definition. */
export const stringLengthBounds = {
  "ThingId": {
    "minimum": 1,
    "maximum": 512
  },
  "LocalId": {
    "minimum": 1,
    "maximum": 256
  },
  "ProviderId": {
    "minimum": 1,
    "maximum": 128
  },
  "Kind": {
    "minimum": 1,
    "maximum": 64
  },
  "Title": {
    "minimum": 0,
    "maximum": 1024
  },
  "DisplayName": {
    "minimum": 1,
    "maximum": 128
  },
  "InstanceLabel": {
    "minimum": 1,
    "maximum": 64
  },
  "BundleIdentifier": {
    "minimum": 1,
    "maximum": 255
  },
  "MethodName": {
    "minimum": 1,
    "maximum": 64
  },
  "FilterField": {
    "minimum": 1,
    "maximum": 32
  },
  "Detail": {
    "minimum": 0,
    "maximum": 512
  },
  "ClientName": {
    "minimum": 1,
    "maximum": 64
  },
  "Query": {
    "minimum": 0,
    "maximum": 512
  },
  "ContextLine": {
    "minimum": 0,
    "maximum": 512
  },
  "Cursor": {
    "minimum": 1,
    "maximum": 128
  },
  "MetadataName": {
    "minimum": 1,
    "maximum": 64
  },
  "MetadataValue": {
    "minimum": 0,
    "maximum": 4096
  },
  "SymbolName": {
    "minimum": 1,
    "maximum": 128
  },
  "ImageBase64": {
    "minimum": 1,
    "maximum": 22000
  },
  "AliasName": {
    "minimum": 1,
    "maximum": 64
  }
} as const;

/** Each integer's bounds, by definition. */
export const integerBounds = {
  "RequestId": {
    "minimum": 0,
    "maximum": 9007199254740991
  },
  "Epoch": {
    "minimum": 1,
    "maximum": 9007199254740991
  },
  "VersionNumber": {
    "minimum": 0,
    "maximum": 65535
  },
  "ProcessId": {
    "minimum": 0,
    "maximum": 4294967295
  },
  "WindowNumber": {
    "minimum": 0,
    "maximum": 9007199254740991
  },
  "Coordinate": {
    "minimum": -1000000,
    "maximum": 1000000
  },
  "Extent": {
    "minimum": 0,
    "maximum": 1000000
  },
  "SearchLimit": {
    "minimum": 1,
    "maximum": 200
  },
  "ListLimit": {
    "minimum": 1,
    "maximum": 1000
  },
  "SnapshotPart": {
    "minimum": 0,
    "maximum": 9999
  },
  "Sequence": {
    "minimum": 0,
    "maximum": 9007199254740991
  },
  "Position": {
    "minimum": 0,
    "maximum": 9007199254740991
  },
  "ErrorCode": {
    "minimum": -32768,
    "maximum": 32767
  }
} as const;

/** The most items each list holds, by definition. */
export const listMaximumItems = {
  "MetadataList": 32,
  "ThingList": 1000,
  "ProvidedThingList": 1000,
  "SearchResultList": 200,
  "SessionSummaryList": 16,
  "ProviderSummaryList": 64,
  "KindDeclarationList": 256,
  "MethodNameList": 32,
  "FilterFieldList": 16,
  "ProviderChangeList": 1000,
  "AliasNameList": 32
} as const;

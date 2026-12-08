/** Activity package (`.nlpka`) and grading types. */

export interface UiLockFlags {
  hideConfigTab: boolean;
  hideDesktopTab: boolean;
  hideServicesTab: boolean;
  lockTopologyEdit: boolean;
}

export type ActivityMode = "none" | "teacher" | "student";

export type ConnectivityMethod = "ping" | "curl";

export type ActivityRuleKind =
  | {
      kind: "interface_ip_check";
      nodeId: string;
      interface: string;
      expectedCidr: string;
    }
  | {
      kind: "route_present_check";
      nodeId: string;
      destination: string;
      via?: string | null;
    }
  | {
      kind: "vlan_active_check";
      nodeId: string;
      vlanId: number;
    }
  | {
      kind: "wifi_ssid_security_check";
      nodeId: string;
      ssid: string;
      requireBand6?: boolean;
      requireMlo?: boolean;
      requireWpa3?: boolean;
    }
  | {
      kind: "service_running_check";
      nodeId: string;
      service: string;
    }
  | {
      kind: "connectivity_check";
      srcNodeId: string;
      target: string;
      method?: ConnectivityMethod;
    };

export type ActivityRule = {
  id: string;
  name: string;
  description?: string;
  points: number;
} & ActivityRuleKind;

export interface ActivityMetadata {
  title: string;
  author: string;
  description: string;
  instructions: string;
  timerMinutes?: number | null;
}

export interface ActivityPackage {
  id: string;
  version: string;
  metadata: ActivityMetadata;
  uiLocks: UiLockFlags;
  teacherPasswordHash?: string | null;
  initialTopology: import("./index").Topology;
  rules: ActivityRule[];
}

export interface RuleEvaluation {
  ruleId: string;
  name: string;
  points: number;
  passed: boolean;
  detail: string;
}

export interface EvaluationReport {
  totalPoints: number;
  earnedPoints: number;
  percent: number;
  results: RuleEvaluation[];
}

export interface ActivitySessionView {
  mode: ActivityMode;
  package: ActivityPackage | null;
  teacherUnlocked: boolean;
  startedAtUnixMs: number | null;
  lastReport: EvaluationReport | null;
  uiLocks: UiLockFlags;
}

export const EMPTY_UI_LOCKS: UiLockFlags = {
  hideConfigTab: false,
  hideDesktopTab: false,
  hideServicesTab: false,
  lockTopologyEdit: false,
};

export function emptyActivityPackage(
  title: string,
  topology: import("./index").Topology,
): ActivityPackage {
  return {
    id: crypto.randomUUID(),
    version: "1.0",
    metadata: {
      title,
      author: "",
      description: "",
      instructions: "",
      timerMinutes: 45,
    },
    uiLocks: {
      hideConfigTab: false,
      hideDesktopTab: false,
      hideServicesTab: false,
      lockTopologyEdit: false,
    },
    teacherPasswordHash: null,
    initialTopology: topology,
    rules: [],
  };
}

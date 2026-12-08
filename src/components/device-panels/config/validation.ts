/** Client-side validators for Config tab forms. */

const IPV4_RE =
  /^(?:(?:25[0-5]|2[0-4]\d|[01]?\d\d?)\.){3}(?:25[0-5]|2[0-4]\d|[01]?\d\d?)$/;
const IPV6_RE =
  /^(?:[0-9a-fA-F]{0,4}:){2,7}[0-9a-fA-F]{0,4}$|^::(?:[0-9a-fA-F]{0,4}:){0,6}[0-9a-fA-F]{0,4}$/;

export function isIpv4(value: string): boolean {
  return IPV4_RE.test(value.trim());
}

export function isIpv6(value: string): boolean {
  const v = value.trim();
  if (!v || v.includes(":::")) return false;
  return IPV6_RE.test(v);
}

export function isIp(value: string): boolean {
  return isIpv4(value) || isIpv6(value);
}

export function parseCidr(value: string): { ip: string; prefix: number } | null {
  const trimmed = value.trim();
  const slash = trimmed.lastIndexOf("/");
  if (slash <= 0) return null;
  const ip = trimmed.slice(0, slash);
  const prefix = Number(trimmed.slice(slash + 1));
  if (!Number.isInteger(prefix)) return null;
  if (isIpv4(ip)) {
    if (prefix < 0 || prefix > 32) return null;
    return { ip, prefix };
  }
  if (isIpv6(ip)) {
    if (prefix < 0 || prefix > 128) return null;
    return { ip, prefix };
  }
  return null;
}

export function isCidr(value: string): boolean {
  return parseCidr(value) !== null;
}

export function isVlanId(value: number | string): boolean {
  const n = typeof value === "number" ? value : Number(value);
  return Number.isInteger(n) && n >= 1 && n <= 4094;
}

export function isHostname(value: string): boolean {
  const v = value.trim();
  if (!v || v.length > 63) return false;
  if (v.startsWith("-") || v.endsWith("-")) return false;
  return /^[A-Za-z0-9](?:[A-Za-z0-9.-]*[A-Za-z0-9])?$/.test(v);
}

export function isAsn(value: number | string): boolean {
  const n = typeof value === "number" ? value : Number(value);
  return Number.isInteger(n) && n >= 1 && n <= 4294967295;
}

/** WPA2-PSK is forbidden when any 6 GHz band is active. */
export function securityAllowedOnBands(
  security: string,
  bands: { band24: boolean; band5: boolean; band6: boolean },
): boolean {
  if (!bands.band6) return true;
  return security === "wpa3_sae" || security === "wpa3_enterprise" || security === "owe";
}

export function channelWidthsForBands(bands: {
  band24: boolean;
  band5: boolean;
  band6: boolean;
}): number[] {
  if (bands.band6) return [20, 40, 80, 160, 320];
  if (bands.band5) return [20, 40, 80, 160];
  return [20, 40];
}

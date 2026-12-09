/** A count and the noun it counts, singular for one: "1 activity", "2 activities". */
export function counted(n: number, one: string, many: string): string {
  return `${n.toLocaleString()} ${n === 1 ? one : many}`;
}

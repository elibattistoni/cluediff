// @ts-expect-error type error without @types/node package
import process from "node:process";

/**
 * The processor time `run` took, in ms: this thread's, or before Node 23.9
 * the whole test process's. Unlike the time on the clock, it hardly grows when other programs keep the computer busy, so
 * a time bound in a test fails for slow code only.
 */
export function cpuMs(run: () => void): number {
  const usage: (before?: object) => { user: number; system: number } =
    process.threadCpuUsage?.bind(process) ?? process.cpuUsage.bind(process);
  const before = usage();
  run();
  const { user, system } = usage(before);
  return (user + system) / 1000;
}

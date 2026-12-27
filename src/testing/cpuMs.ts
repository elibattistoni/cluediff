// @ts-expect-error type error without @types/node package
import process from "node:process";

/**
 * The processor time `run` took on this thread, in ms. Unlike the time on
 * the clock, it hardly grows when other programs keep the computer busy, so
 * a time bound in a test fails for slow code only.
 */
export function cpuMs(run: () => void): number {
  const before = process.threadCpuUsage();
  run();
  const { user, system } = process.threadCpuUsage(before);
  return (user + system) / 1000;
}

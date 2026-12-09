import { describe, expect, it } from 'vitest';
import { formatBytes, formatRateTick, formatShortTimeSeconds } from './format';

describe('formatBytes', () => {
  it('formats zero correctly', () => {
    expect(formatBytes(0)).toBe('0 B');
  });

  it('formats byte values under 1024 B', () => {
    expect(formatBytes(1)).toBe('1 B');
    expect(formatBytes(512)).toBe('512 B');
    expect(formatBytes(1023)).toBe('1023 B');
  });

  it('formats KB, MB, GB, and TB values', () => {
    expect(formatBytes(1024)).toBe('1.0 KB');
    expect(formatBytes(1536)).toBe('1.5 KB');
    expect(formatBytes(1024 * 1024)).toBe('1.0 MB');
    expect(formatBytes(50 * 1024 * 1024)).toBe('50.0 MB');
    expect(formatBytes(150 * 1024 * 1024)).toBe('150 MB');
    expect(formatBytes(1024 * 1024 * 1024)).toBe('1.0 GB');
    expect(formatBytes(5 * 1024 * 1024 * 1024 * 1024)).toBe('5.0 TB');
  });

  it('formats huge numbers up to TB without overflowing units', () => {
    const petabyte = 1024 * 1024 * 1024 * 1024 * 1024;
    expect(formatBytes(petabyte)).toBe('1024 MB'.replace('MB', 'TB'));
  });

  it('neutralizes negative values to em-dash (6d05693 negative unattributed regression)', () => {
    expect(formatBytes(-1)).toBe('—');
    expect(formatBytes(-1000)).toBe('—');
    expect(formatBytes(-1024 * 1024)).toBe('—');
  });

  it('handles NaN and non-finite values safely', () => {
    expect(formatBytes(NaN)).toBe('—');
    expect(formatBytes(Infinity)).toBe('—');
    expect(formatBytes(-Infinity)).toBe('—');
  });
});

describe('formatRateTick', () => {
  it('adapts the unit to the tick scale instead of collapsing to 0.0M', () => {
    expect(formatRateTick(0)).toBe('0');
    expect(formatRateTick(500)).toBe('500');
    expect(formatRateTick(12_000)).toBe('12K');
    expect(formatRateTick(45_000)).toBe('45K');
    expect(formatRateTick(400_000)).toBe('400K');
    expect(formatRateTick(1_200_000)).toBe('1.2M');
    expect(formatRateTick(12_000_000)).toBe('12M');
  });

  it('never returns the same label for distinct quiet-link ticks', () => {
    const ticks = [0, 5_000, 10_000, 15_000, 20_000].map(formatRateTick);
    expect(new Set(ticks).size).toBe(ticks.length);
  });

  it('handles non-finite and negative values safely', () => {
    expect(formatRateTick(NaN)).toBe('0');
    expect(formatRateTick(-1)).toBe('0');
  });
});

describe('formatShortTimeSeconds', () => {
  it('distinguishes samples within the same minute', () => {
    const base = 1_736_000_000;
    const labels = [0, 1, 2].map((offset) => formatShortTimeSeconds(base + offset));
    expect(new Set(labels).size).toBe(3);
  });

  it('returns an em-dash for invalid input', () => {
    expect(formatShortTimeSeconds(0)).toBe('—');
    expect(formatShortTimeSeconds(NaN)).toBe('—');
  });
});

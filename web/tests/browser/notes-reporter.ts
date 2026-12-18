// A reporter that lists, at the end of a run, every test that was skipped
// and everything a test could not check, each with its reason. The standard
// list shows that a test was skipped and not why; a skipped check must never
// pass for a tested one.

import type { Reporter, TestCase, TestResult } from '@playwright/test/reporter';

class NotesReporter implements Reporter {
  private readonly notes = new Set<string>();

  onTestEnd(test: TestCase, result: TestResult): void {
    const project = test.parent.project()?.name ?? '?';
    for (const annotation of [...test.annotations, ...result.annotations]) {
      if (annotation.type !== 'skip' && annotation.type !== 'not tested') continue;
      const what = annotation.type === 'skip' ? 'skipped' : 'not tested';
      this.notes.add(`  [${project}] ${test.title}\n      ${what}: ${annotation.description ?? 'no reason given'}`);
    }
  }

  onEnd(): void {
    if (this.notes.size === 0) {
      console.log('\nNothing was skipped and nothing was left untested.');
      return;
    }
    console.log(`\nSkipped or not tested (${this.notes.size}):`);
    for (const note of this.notes) console.log(note);
  }

  printsToStdio(): boolean {
    return false;
  }
}

export default NotesReporter;

console.log(globalThis.ts.transpileModule('let x: number = 1; class A { f(a: string): void {} } enum E{A,B}',{compilerOptions:{target:1}}).outputText.replace(/\s+/g,' '));

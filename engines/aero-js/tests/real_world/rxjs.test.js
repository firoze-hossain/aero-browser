var r=globalThis.rxjs; var out=[]; r.of(1,2,3,4).pipe(r.operators.filter(x=>x%2==0),r.operators.map(x=>x*10)).subscribe(v=>out.push(v)); console.log(out.join());

var V=globalThis.Vue; var s=V.reactive({n:1}); var log=[]; V.watchEffect(()=>log.push(s.n)); s.n=2; s.n=3; console.log(V.version, V.nextTick?'tick':'', log.join());

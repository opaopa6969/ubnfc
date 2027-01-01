# 試作: 生成済みの LL(1) 表を、表を解釈せずに状態ごとの関数へ機械的に開く（文法には依らない）。
import re,sys,shutil,pathlib
W=pathlib.Path(sys.argv[1]); P=W/'proto'
def rust(src,dst,direct,inp):
    shutil.copytree(src,dst,dirs_exist_ok=True)
    rt=(dst/'runtime.rs').read_text(); ps=(dst/'parser.rs').read_text()
    if direct:
        body=rt[rt.index('static LL1_TABLE'):]; body=body[body.index('[\n')+2:body.index('\n];')]
        ops=[l.strip().rstrip(',') for l in body.split('\n')]
        scans=set(map(int,re.findall(r'^(\d+)=>Some\(self\.s',ps,re.M)))
        out=['impl<const DIAG:bool> Session<\'_,DIAG> {']
        def pat(rs): return '|'.join(f'{a}..={b}' for a,b in rs)
        for i,o in enumerate(ops):
            k=re.match(r'Ll1Op::(\w+)(?:\((.*)\))?$',o); kind,a=k[1],k[2]
            if i in scans: b=f'match self.s{i}(p) {{Some(n)=>p+n,None=>F}}'
            elif kind=='Sequence': b=''.join(f'let p=self.l{t}(p,d);if p>=B {{return p;}}' for t in re.findall(r'\d+',a))+'p'
            elif kind=='Choice':
                arms=re.findall(r'\(&\[((?:\(\d+, \d+\)(?:, )?)+)\], (\d+)\)',a)
                b='match self.input.cp_at(p).map_or(u32::MAX,|(c,_)|c as u32) {'+''.join(pat(re.findall(r'(\d+), (\d+)',r))+f'=>self.l{t}(p,d),' for r,t in arms)+'_=>F}'
            elif kind=='Optional': b=f'let q=self.l{a}(p,d);if q==F {{p}} else {{q}}'
            elif kind=='Repeat':
                t,mn,mx=re.match(r'(\d+),(\d+),(.*)',a).groups(); mx=re.sub(r'\D','',mx)
                b=f'let mut p=p;let mut n=0u64;loop {{{"if n=="+mx+" {break;}" if mx else ""}let q=self.l{t}(p,d);if q==F {{break;}}if q==B||q==p {{return B;}}p=q;n+=1;}}'+(f'if n<{mn} {{F}} else {{p}}' if mn!='0' else 'let _=n;p')
            elif kind=='Call': b=f'if d>=32||self.depth.saturating_add(d)>=self.options.max_depth {{return B;}}self.l{a}(p,d+1)'
            elif kind=='Literal':
                w,bd=re.match(r'(".*"),(true|false)$',a).groups(); n=len(eval(w).encode())
                b=f'if self.input.bytes().get(p..).is_some_and(|t|t.starts_with({w}.as_bytes()))'+(f'&&!self.input.identifier_byte_at(p+{n})' if bd=='true' else '')+f' {{p+{n}}} else {{F}}'
            elif kind=='Class': b=f'match self.input.cp_at(p) {{Some((c,n)) if matches!(c as u32,{pat(re.findall(r"(\d+), (\d+)",a))})=>p+n,_=>F}}'
            elif kind=='Eof': b='if p==self.text.len() {p} else {F}'
            out.append(f'#[allow(unused_variables)] fn l{i}(&self,p:usize,d:usize)->usize {{const F:usize=usize::MAX;const B:usize=usize::MAX-1;{b}}}')
        out.append('}'); ps+='\n'+'\n'.join(out)+'\n'
        ps,n=re.subn(r'self\.ll1_run\((\d+),state\.consumed,\|i,p\|self\.ll1_scan\(i,p\)\)',r'Some(self.l\1(state.consumed,0)).filter(|&q|q<usize::MAX-1)',ps); assert n
        ps=ps.replace('let p=self.l','let p=self.l')
    if inp:
        f=dst/'rt/input.rs'; s=f.read_text(); i=s.index('            for (cp, (byte, ch)) in'); j=s.index('            let last =',i)
        s=s[:i]+'''            let b=input.bytes;let mut i=0;let mut extra=0;
            while i<b.len() {
                if let Some(c)=b.get(i..i+8) { if u64::from_ne_bytes(c.try_into().unwrap())&0x8080808080808080==0 {i+=8;continue;} }
                let f=b[i];
                if f<0x80 {i+=1;continue;}
                let n=if f>=0xf0 {4} else if f>=0xe0 {3} else {2};
                i+=n;extra+=n-1;input.non_ascii.push(NonAsciiEnd{byte:i,cp:i-extra});
            }
'''+s[j:]; f.write_text(s)
    (dst/'runtime.rs').write_text(rt);(dst/'parser.rs').write_text(ps)
src=W/'ubnfc/rust/json'
rust(src,P/'direct',True,False); rust(src,P/'input',False,True); rust(src,P/'both',True,True)
for n in('direct','input','both'):
    c=P/n/'Cargo.toml'; c.write_text(re.sub(r'name = "gen-json"',f'name = "gen-{n}"',c.read_text()))
# Java
shutil.copytree(W/'ubnfc/java/src/gen/json',P/'java/gen/json',dirs_exist_ok=True)
f=P/'java/gen/json/JsonParser.java'; s=f.read_text()
ops=re.findall(r'^\s+ops\[(\d+)\] = Ll1Machine\.(\w+)\((null|JsonParser::scan\d+)(?:, )?(.*)\);$',s,re.M); out=[]
def cond(r): return '||'.join(f'c>={a}&&c<={b}' for a,b in zip(r[::2],r[1::2]))
SUR='if(c>=0xd800&&c<=0xdfff)return -2;'; CP='int c=p<t.length?Session.cpAt(t,p):-1;'+SUR
for i,k,sc,a in ops:
    if sc!='null': b=f'long r=scan{i}(t,p);return r<0?-1:(int)(r>>>1);'
    elif k=='sequence': b=''.join(f'p=l{x}(t,p,d,m);if(p<0)return p;' for x in re.findall(r'\d+',a))+'return p;'
    elif k=='choice':
        pd=a.split(',')[0]; b=(f'if({pd}>m-d)return -2;' if pd!='0' else '')+CP+''.join(f'if({cond(re.findall(chr(92)+"d+",r))})return l{x}(t,p,d,m);' for x,r in re.findall(r'Edge\((\d+), new int\[\]\{([\d,]+)\}',a))+'return -1;'
    elif k=='optional': b=f'int q=l{a}(t,p,d,m);return q==-1?p:q;'
    elif k=='repeat':
        x,mn,mx=[y.strip() for y in a.split(',')]; b=f'int n=0;while(n<{mx}){{int q=l{x}(t,p,d,m);if(q==-1)break;if(q==-2||q==p)return -2;p=q;n++;}}return n<{mn}?-1:p;'
    elif k=='call': b=f'if(d>=32||d>=m)return -2;return l{a}(t,p,d+1,m);'
    elif k=='literal':
        w,bd=re.match(r'(".*"), (true|false)$',a).groups(); n=len(eval(w)); b=f'if(!Session.startsWith(t,p,{w}))return -1;'+(f'int e=p+{n};if(e<t.length&&Session.identifierChar(Session.cpAt(t,e)))return -1;' if bd=='true' else '')+f'return p+{n};'
    elif k=='characterClass': b=CP+f'return {cond(re.findall(chr(92)+"d+",a[a.index("{"):]))}?p+Character.charCount(c):-1;'
    elif k=='eof': b='return p==t.length?p:-1;'
    out.append(f'    private static int l{i}(char[] t,int p,int d,int m){{{b}}}')
s=s.replace('s.recognizeLl1(LL1, 0, f)','s.recognizeDirect(l0(s.chars, f.c, 0, s.ll1Depth()), f)')
k=s.rindex('}'); s=s[:k]+'\n'.join(out)+'\n}\n'; f.write_text(s)
f=P/'java/gen/json/internal/Session.java'; s=f.read_text()
s=s.replace('    public Match recognizeLl1(','''    public int ll1Depth() { return options.maxDepth() - depth; }
    public Match recognizeDirect(int end, Frame f) { if (end < 0) return null; int start = f.c; f.c = end; f.m = end; progressAt(end); return success(start, end); }
    public Match recognizeLl1(''',1); f.write_text(s)
f=P/'java/gen/json/internal/Session.java'; s=f.read_text(); s=s.replace('static boolean identifierChar','public static boolean identifierChar').replace('public public','public').replace('private public','public'); f.write_text(s)
# 試作 2: 同じ関数で、写像のある規則の完了時に後順の節点（規則・span・子の数）を 1 本の Vec へ積む。巻戻しは truncate。
if (P/'tree').exists(): shutil.rmtree(P/'tree')
shutil.copytree(P/'both',P/'tree'); f=P/'tree/Cargo.toml'; f.write_text(f.read_text().replace('gen-both','gen-tree'))
f=P/'tree/parser.rs'; s=f.read_text(); i=s.index('#[allow(unused_variables)] fn l0('); h,t=s[:i],s[i:]
t=t.replace('(&self,p:usize,d:usize)','(&self,p:usize,d:usize,o:&mut Vec<[u32;6]>)').replace('(p,d)','(p,d,o)')
t=t.replace('let q=self.l','let z=o.len();let q=self.l').replace('if q==F {p}','if q==F {o.truncate(z);p}').replace('if q==F {break;}','if q==F {o.truncate(z);break;}')
t=re.sub(r'self\.l(\d+)\(p,d\+1\)',lambda m: f'self.l{m[1]}(p,d+1,o)' if m[1] in('5','12','61','67','93','99','103') else f'{{let z=o.len();let q=self.l{m[1]}(p,d+1,o);if q<B {{let n=(o.len()-z) as u32;o.push([{m[1]},p as u32,q as u32,n,z as u32,0]);}}q}}',t)
h=re.sub(r'self\.l(\d+)\(state\.consumed,0\)',r'self.l\1(state.consumed,0,&mut nodes)',h)
h=h.replace('if let Some(end)=Some(self.l','let mut nodes=std::mem::take(&mut self.proto);nodes.clear();let got=Some(self.l').replace('.filter(|&q|q<usize::MAX-1) {','.filter(|&q|q<usize::MAX-1);self.statistics.ast_nodes=nodes.len();self.proto=nodes;if let Some(end)=got {')
f.write_text(h+t)
f=P/'tree/runtime.rs'; s=f.read_text(); m=re.search(r'struct Session<[^{]*\{',s); s=s[:m.end()]+' pub proto:Vec<[u32;6]>,'+s[m.end():]
i=s.index('        Self {\n            stream_cache'); s=s[:i]+'        Self { proto:Vec::new(),'+s[i+14:]
f.write_text(s)

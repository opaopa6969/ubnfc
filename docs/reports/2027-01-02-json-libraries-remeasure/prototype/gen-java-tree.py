# 試作 3（Java）: 同じ関数で、写像のある規則の完了時に節点（規則・span・子の数）を 1 本の int[] へ積み、
# 最後に写像の record（JsonAST）を後順に 1 回で組む。span は int[] に残る。巻戻しは長さを戻すだけ。
import re,sys,pathlib
P=pathlib.Path(sys.argv[1]); s=(P/'java/gen/json/JsonParser.java').read_text()
scan=dict(re.findall(r'(private static long (scan\d+)\(.*?\n    \}\n)',s,re.S) and [(n,b) for b,n in re.findall(r'(    private static long (scan\d+)\(.*?\n    \}\n)',s,re.S)])
ls=re.findall(r'    private static int l\d+\(.*\n',s); body=''.join(ls)
body=body.replace('int d,int m)','int d,int m,T o)').replace('(t,p,d,m)','(t,p,d,m,o)')
body=re.sub(r'int q=(l\d+)',r'int z=o.n;int q=\1',body).replace('return q==-1?p:q;','if(q==-1){o.n=z;return p;}return q;').replace('if(q==-1)break;','if(q==-1){o.n=z;break;}')
MAP={'20':'O','34':'M','40':'A','54':'S','83':'N','114':'T','116':'F','118':'U'}
def call(m):
    x=m[1]
    if x not in MAP: return f'return l{x}(t,p,d+1,m,o);'
    return f'int z=o.n,q=l{x}(t,p,d+1,m,o);if(q>=0)o.push({x},p,q,z);return q;'
body=re.sub(r'return l(\d+)\(t,p,d\+1,m\);',call,body)
k0=re.findall(r'    (?:private|public) static final int\[\] K0 = .*?;\n',s,re.S) or re.findall(r'    private static final .*?K0 ?=.*?;\n',s)
body=body.replace('Session.','S.')
out='''package gen.json;
import gen.json.JsonAST.*;import java.util.*;
public class Tree{
 static final class T{int[] a=new int[1<<12];int n;void push(int r,int s,int e,int z){if(n+4>a.length)a=Arrays.copyOf(a,a.length*2);a[n++]=r;a[n++]=s;a[n++]=e;a[n++]=z;}}
 static final T POOL=new T();
 static final class S{static int cpAt(char[] t,int p){return gen.json.internal.Session.cpAt(t,p);}static boolean startsWith(char[] t,int p,String w){return gen.json.internal.Session.startsWith(t,p,w);}static boolean identifierChar(int c){return gen.json.internal.Session.identifierChar(c);}}
 static final class Session{static int cpAt(char[] t,int p){return gen.json.internal.Session.cpAt(t,p);}}
 public static int nodes;
 public static Object parse(String x){char[] t=x.toCharArray();T o=POOL;o.n=0;int e=l0(t,0,0,10000,o);if(e<0)return null;nodes=o.n/4;return new JsonDocument(new B(x,o).node(o.n));}
 static final class B{final String x;final int[] a;B(String x,T o){this.x=x;a=o.a;}
  // at は節点の終わりの添字。子は後順で直前に並ぶので、後ろから前へ読んで配列を逆に埋める。
  Object node(int at){int r=a[at-4],s=a[at-3],e=a[at-2],z=a[at-1];switch(r){
   case 20:{Object[] k=kids(at-4,z);return new ObjectNode((List<MemberNode>)(List)Arrays.asList(k));}
   case 40:{Object[] k=kids(at-4,z);return new ArrayNode((List)Arrays.asList(k));}
   case 34:{Object[] k=kids(at-4,z);return new MemberNode((StringNode)k[0],(VALUE)k[1]);}
   case 54:return new StringNode(x.substring(s+1,e-1));case 83:return new NumberNode(x.substring(s,e));
   case 114:return new TrueNode();case 116:return new FalseNode();default:return new NullNode();}}
  Object[] kids(int end,int z){int n=0;for(int i=end;i>z;i=a[i-1])n++;Object[] k=new Object[n];for(int i=end;i>z;i=a[i-1])k[--n]=node(i);return k;}}
'''
ast=(P/'java/gen/json/JsonAST.java').read_text(); m=re.search(r'record MemberNode\((.*?)\)',ast); types=[x.split()[-2] for x in m[1].split(', ')]; out=out.replace('(StringNode)k[0]',f'({types[0]})k[0]').replace('VALUE',types[1])
out+=''.join(k0[:1])+body+''.join(scan.values())+'}\n'
(P/'java/gen/json/Tree.java').write_text(out)
(P/'K.java').write_text('''import java.nio.file.*;public class K{static volatile Object k;public static void main(String[] a)throws Exception{String t=Files.readString(Path.of(a[1]));boolean tr=a[0].equals("tree");var o=gen.json.api.ParseOptions.DEFAULT.withObservations(false,false);
Runnable r=tr?()->k=gen.json.Tree.parse(t):()->k=gen.json.JsonParser.parse(t,o).ast().get();r.run();if(tr){if(!gen.json.JsonParser.parse(t,o).ast().get().equals(k))throw new Error("木が違う");System.out.println("木は一致 nodes "+gen.json.Tree.nodes);}
long s=System.nanoTime();int w=0;while(System.nanoTime()-s<6e9||w<100){r.run();w++;}double m=1e9;for(int q=0;q<25;q++){int n=Math.max(1,3000000/t.length());s=System.nanoTime();for(int i=0;i<n;i++)r.run();m=Math.min(m,(System.nanoTime()-s)/1e3/n);}var b=(com.sun.management.ThreadMXBean)java.lang.management.ManagementFactory.getThreadMXBean();long id=Thread.currentThread().threadId(),c=b.getThreadAllocatedBytes(id);r.run();c=b.getThreadAllocatedBytes(id)-c;System.out.printf("java-%s-%s min %.5f us/byte alloc %,d%n",a[0],Path.of(a[1]).getFileName(),m/Files.size(Path.of(a[1])),c);}}''')

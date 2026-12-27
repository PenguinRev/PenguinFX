#include <cstdint>
#include <cstring>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>
#include <mutex>
#include <thread>
#include <memory>
#include <condition_variable>
#include <cerrno>
#include <algorithm>
#include <unistd.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/stat.h>
#include <stdarg.h>
#include <fcntl.h>
#include "../../penguinfx-core-abi/include/pfx_core.h"

namespace {
constexpr uint32_t MAGIC = 0x31504851;
constexpr uint16_t VERSION = 1;
constexpr size_t HEADER = 40, MAX_CMD = 4096, MAX_MSG = 65536, MAX_BODY = 16*1024*1024;
constexpr uint16_t OP_HELLO = 1, OP_SEND_REQUEST = 2, OP_SEND_ACK = 3, OP_SEND_REPLY = 4,
                   OP_ERROR = 5, OP_RECV_PACKET = 6, OP_LOGIN_STATE = 7;
struct Frame {
    uint16_t op = 0; uint32_t rid = 0; int32_t status = 0; uint32_t flags = 0; uint64_t value0 = 0;
    std::string cmd, msg; std::vector<uint8_t> body;
};
int g_pid = 0;
std::string g_dir;
bool g_started = false;
std::mutex g_start_mu;

void tlog(const char* fmt, ...) {
    char b[512]; va_list ap; va_start(ap, fmt);
    int n = vsnprintf(b, sizeof(b), fmt, ap); va_end(ap);
    if (n <= 0) return;
    size_t left = std::min(static_cast<size_t>(n), sizeof(b)-1);
    char p[64]; snprintf(p, sizeof(p), "/tmp/pfx-trans-%d.log", (int)getpid());
    int fd = open(p, O_WRONLY|O_CREAT|O_APPEND|O_CLOEXEC, 0600);
    if (fd < 0) return;
    const char* cur = b;
    while (left) { ssize_t r = write(fd, cur, left); if (r < 0 && errno == EINTR) continue;
        if (r <= 0) break;
        cur += r; left -= r; }
    close(fd);
}

uint32_t rd32(const uint8_t* p){uint32_t v;memcpy(&v,p,4);return v;}
uint16_t rd16(const uint8_t* p){uint16_t v;memcpy(&v,p,2);return v;}
uint64_t rd64(const uint8_t* p){uint64_t v;memcpy(&v,p,8);return v;}
void wr16(std::vector<uint8_t>& o,uint16_t v){uint8_t b[2];memcpy(b,&v,2);o.insert(o.end(),b,b+2);}
void wr32(std::vector<uint8_t>& o,uint32_t v){uint8_t b[4];memcpy(b,&v,4);o.insert(o.end(),b,b+4);}
void wr64(std::vector<uint8_t>& o,uint64_t v){uint8_t b[8];memcpy(b,&v,8);o.insert(o.end(),b,b+8);}

bool read_all(int fd, void* buf, size_t n){
    auto* p=static_cast<uint8_t*>(buf);
    while(n){ssize_t r=read(fd,p,n);if(r<0&&errno==EINTR)continue;if(r<=0)return false;p+=r;n-=r;}return true;
}
bool write_all(int fd,const void* buf,size_t n){
    auto* p=static_cast<const uint8_t*>(buf);
    while(n){ssize_t r=send(fd,p,n,MSG_NOSIGNAL);if(r<0&&errno==EINTR)continue;if(r<=0)return false;p+=r;n-=r;}return true;
}

bool read_frame(int fd, Frame& f){
    uint8_t h[HEADER]; if(!read_all(fd,h,HEADER)) return false;
    if(rd32(h)!=MAGIC||rd16(h+4)!=VERSION) return false;
    f.op=rd16(h+6); f.rid=rd32(h+8); f.status=(int32_t)rd32(h+12); f.flags=rd32(h+16);
    uint32_t cl=rd32(h+20),ml=rd32(h+24),bl=rd32(h+28); f.value0=rd64(h+32);
    if(cl>MAX_CMD||ml>MAX_MSG||bl>MAX_BODY) return false;
    std::vector<uint8_t> b(static_cast<size_t>(cl)+ml+bl);
    if(!b.empty()&&!read_all(fd,b.data(),b.size())) return false;
    f.cmd.clear(); f.msg.clear();
    if(cl) f.cmd.assign(reinterpret_cast<const char*>(b.data()),cl);
    if(ml) f.msg.assign(reinterpret_cast<const char*>(b.data()+cl),ml);
    f.body.assign(b.begin()+cl+ml,b.end()); return true;
}

bool send_frame(int fd,uint16_t op,uint32_t rid,int32_t status,uint32_t flags,uint64_t v0,
                const std::string& cmd,const std::string& msg,const std::vector<uint8_t>& body){
    if(cmd.size()>MAX_CMD||msg.size()>MAX_MSG||body.size()>MAX_BODY) return false;
    std::vector<uint8_t> o; o.reserve(HEADER+cmd.size()+msg.size()+body.size());
    wr32(o,MAGIC); wr16(o,VERSION); wr16(o,op); wr32(o,rid); wr32(o,(uint32_t)status); wr32(o,flags);
    wr32(o,(uint32_t)cmd.size()); wr32(o,(uint32_t)msg.size()); wr32(o,(uint32_t)body.size()); wr64(o,v0);
    o.insert(o.end(),cmd.begin(),cmd.end()); o.insert(o.end(),msg.begin(),msg.end()); o.insert(o.end(),body.begin(),body.end());
    return write_all(fd,o.data(),o.size());
}

// Only the reader closes the descriptor. Callback writers hold this object, never a raw fd.
struct Connection {
    explicit Connection(int f):fd(f) {}
    std::mutex mu; int fd;
    ~Connection(){ close_connection(); }
    void close_connection(){std::lock_guard<std::mutex> lk(mu);if(fd>=0){close(fd);fd=-1;}}
    bool send(uint16_t op,uint32_t rid,int32_t status=0,uint32_t flags=0,uint64_t value=0,
              const std::string& msg="",const std::vector<uint8_t>& body={}){
        std::lock_guard<std::mutex> lk(mu);
        if(fd<0) return false;
        if(send_frame(fd,op,rid,status,flags,value,"",msg,body)) return true;
        shutdown(fd,SHUT_RDWR); return false;
    }
};

std::string runtime_dir(){
    char p[64]; snprintf(p,sizeof(p),"/proc/%d/environ",g_pid); FILE* fp=fopen(p,"rb");
    if(fp){std::string d;char b[4096];size_t n;while((n=fread(b,1,sizeof(b),fp))>0)d.append(b,n);fclose(fp);
        size_t i=0;while(i<d.size()){size_t j=d.find('\0',i);if(j==std::string::npos)break;std::string e=d.substr(i,j-i);
            const char* k1="SNOWLUMA_HOOK_RUNTIME_DIR=";const char* k2="XDG_RUNTIME_DIR=";
            if(e.rfind(k1,0)==0)return e.substr(strlen(k1));
            if(e.rfind(k2,0)==0)return e.substr(strlen(k2));
            i=j+1;}}
    snprintf(p,sizeof(p),"/tmp/snowluma-%d",(int)getuid()); return p;
}

struct ReplyCtx {
    std::shared_ptr<Connection> connection; uint32_t rid;
    std::mutex mu; bool accepted=false, completed=false;
    int status=0; std::string msg; std::vector<uint8_t> body;
    ReplyCtx(std::shared_ptr<Connection> c,uint32_t r):connection(std::move(c)),rid(r){}
    void deliver(){connection->send(OP_SEND_REPLY,rid,status,0,0,msg,body);}
};
void on_reply(int status,const char* msg,const uint8_t* body,size_t len,void* user){
    // Core owns this token only on acceptance; exactly one callback may consume it.
    std::unique_ptr<std::shared_ptr<ReplyCtx>> token(static_cast<std::shared_ptr<ReplyCtx>*>(user));
    auto c=*token;
    std::lock_guard<std::mutex> lk(c->mu);
    size_t ml=msg?strnlen(msg,MAX_MSG+1):0;
    if(len>MAX_BODY||ml>MAX_MSG||(len&&!body)){
        c->status=1; c->msg="invalid or oversized core reply";
    } else {
        c->status=status; if(ml)c->msg.assign(msg,ml);
        if(len)c->body.assign(body,body+len);
    }
    c->completed=true;
    if(c->accepted)c->deliver();
}

void handle_client(int fd,bool is_control){
    auto connection=std::make_shared<Connection>(fd);
    if(!connection->send(OP_HELLO,0,0,0,(uint64_t)g_pid,g_dir+"/mojo."+std::to_string(g_pid)+".control.sock"))return;
    // Snapshot only: a real core login-change subscription is not implemented.
    uint64_t uin=pfx_core_uin();
    if(!connection->send(OP_LOGIN_STATE,0,uin?1:0,uin?0x4:0,uin,std::to_string(uin)))return;
    Frame f;
    while(read_frame(fd,f)){
        if(!is_control){connection->send(OP_ERROR,f.rid,1,0,0,"receive socket does not accept requests");continue;}
        if(f.op!=OP_SEND_REQUEST){connection->send(OP_ERROR,f.rid,1,0,0,"unknown operation");continue;}
        if(f.flags!=0){connection->send(OP_ERROR,f.rid,1,0,0,"request flags are unsupported");continue;}
        if(f.cmd.empty()||f.cmd.find('\0')!=std::string::npos){
            connection->send(OP_ERROR,f.rid,1,0,0,"cmd must be nonempty and contain no NUL");continue;
        }
        if(f.cmd=="PenguinFX.SendOidb"&&f.body.size()<8){
            connection->send(OP_ERROR,f.rid,1,0,0,"SendOidb requires an 8-byte header");continue;
        }
        auto c=std::make_shared<ReplyCtx>(connection,f.rid);
        auto* token=new std::shared_ptr<ReplyCtx>(c);
        int rc;
        if(f.cmd=="PenguinFX.SendOidb"){
            rc=pfx_core_send_oidb(rd32(f.body.data()),rd32(f.body.data()+4),
                f.body.size()>8?f.body.data()+8:nullptr,f.body.size()-8,on_reply,token);
        } else {
            rc=pfx_core_send_cmd(f.cmd.c_str(),f.body.empty()?nullptr:f.body.data(),f.body.size(),on_reply,token);
        }
        if(rc!=0){
            // ABI: rejection never invokes the callback.
            delete token; connection->send(OP_ERROR,f.rid,rc,0,0,"core rejected");
        } else {
            // Serialize ACK and completion, including callbacks occurring inside send().
            std::lock_guard<std::mutex> lk(c->mu);
            connection->send(OP_SEND_ACK,f.rid,0,1);
            c->accepted=true; if(c->completed)c->deliver();
        }
    }
    connection->close_connection();
}

int make_listener(const std::string& path){
    sockaddr_un a{}; a.sun_family=AF_UNIX;
    if(path.size()>=sizeof(a.sun_path)){errno=ENAMETOOLONG;return -1;}
    int fd=socket(AF_UNIX,SOCK_STREAM|SOCK_CLOEXEC,0); if(fd<0)return -1;
    // Do not remove pre-existing files or live sockets.
    memcpy(a.sun_path,path.c_str(),path.size()+1);
    if(bind(fd,(sockaddr*)&a,sizeof(a))!=0){close(fd);return -1;}
    if(listen(fd,16)!=0){close(fd);unlink(path.c_str());return -1;} return fd;
}

void accept_loop(int lfd,bool is_control){
    for(;;){
        int c=accept4(lfd,nullptr,nullptr,SOCK_CLOEXEC);
        if(c<0){if(errno==EINTR)continue;tlog("accept err %d\n",errno);break;}
        try {std::thread(handle_client,c,is_control).detach();} catch (...) {close(c);}
    }
    close(lfd);
}
struct StartGate {std::mutex mu;std::condition_variable cv;bool ready=false,cancel=false;};
void gated_accept(std::shared_ptr<StartGate> gate,int fd,bool control){
    std::unique_lock<std::mutex> lk(gate->mu);
    gate->cv.wait(lk,[&]{return gate->ready;});
    bool cancel=gate->cancel;lk.unlock();if(!cancel)accept_loop(fd,control);
}
}

extern "C" int pfx_trans_start() {
    std::lock_guard<std::mutex> start_lock(g_start_mu);
    if(g_started) return 1;
    { char cb[512]={0}; int f=open("/proc/self/cmdline",O_RDONLY|O_CLOEXEC); if(f>=0){
        ssize_t n;do{n=read(f,cb,sizeof(cb)-1);}while(n<0&&errno==EINTR);close(f);
        if(n>0){for(ssize_t i=0;i<n;++i)if(cb[i]=='\0')cb[i]=' ';}
      } if(strstr(cb,"--type=")) return 0; }
    g_pid=(int)getpid(); g_dir=runtime_dir();
    if(mkdir(g_dir.c_str(),0700)!=0&&errno!=EEXIST)return 0;
    std::string cp=g_dir+"/mojo."+std::to_string(g_pid)+".control.sock";
    std::string rp=g_dir+"/mojo."+std::to_string(g_pid)+".recv.sock";
    int cl=make_listener(cp);if(cl<0)return 0;
    int rl=make_listener(rp);
    if(rl<0){close(cl);unlink(cp.c_str());return 0;}
    std::shared_ptr<StartGate> gate; std::thread ct,rt;
    try {
        gate=std::make_shared<StartGate>();
        ct=std::thread(gated_accept,gate,cl,true);rt=std::thread(gated_accept,gate,rl,false);
    } catch (...) {
        if(gate){{std::lock_guard<std::mutex> lk(gate->mu);gate->cancel=true;gate->ready=true;}gate->cv.notify_all();}
        if(ct.joinable())ct.join();
        if(rt.joinable())rt.join();
        close(cl);close(rl);unlink(cp.c_str());unlink(rp.c_str());return 0;
    }
    g_started=true;
    {std::lock_guard<std::mutex> lk(gate->mu);gate->ready=true;}gate->cv.notify_all();
    ct.detach();rt.detach();return 1;
}

extern "C" int snowluma_linux_hook_start_dynamic() { return pfx_trans_start(); }

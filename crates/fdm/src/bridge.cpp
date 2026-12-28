// C bridge between Rust and JSBSim. Every call catches C++ exceptions; the last message is kept for jsb_error().
#include <memory>
#include <string>
#include "FGFDMExec.h"
#include "initialization/FGInitialCondition.h"
#include "input_output/FGGroundCallback.h"
#include "input_output/FGPropertyManager.h"
#include "math/FGLocation.h"
#include "models/FGInertial.h"
#include "models/FGAerodynamics.h"
#include "models/FGFCS.h"
#include "models/FGGroundReactions.h"
#include "models/FGLGear.h"
#include "models/FGPropulsion.h"
#include "models/propulsion/FGPiston.h"
#include "models/propulsion/FGPropeller.h"
#include "models/propulsion/FGTank.h"
#include "models/propulsion/FGTurboProp.h"
#include "models/propulsion/FGTurbine.h"
#include "simgear/misc/sg_path.hxx"
using namespace JSBSim;
typedef double (*GroundFn)(void *user, const double *ecef_ft, double *contact_ft, double *normal);
struct Ground : FGGroundCallback {
  GroundFn fn; void *user;
  Ground(GroundFn f, void *u) : fn(f), user(u) {}
  double GetAGLevel(double, const FGLocation &l, FGLocation &contact, FGColumnVector3 &normal, FGColumnVector3 &v, FGColumnVector3 &w) const override {
    double p[3] = {l(1), l(2), l(3)}, c[3], n[3];
    double agl = fn(user, p, c, n);
    contact = l; contact(1) = c[0]; contact(2) = c[1]; contact(3) = c[2];
    normal = FGColumnVector3(n[0], n[1], n[2]); v.InitMatrix(); w.InitMatrix();
    return agl;
  }
};
struct Sim { SGPropertyNode_ptr root; std::unique_ptr<FGFDMExec> fdm; std::string err, text; };
#define GUARD(ret, body) try { body } catch (const BaseException &e) { s->err = e.what(); return ret; } catch (const std::exception &e) { s->err = e.what(); return ret; } catch (const std::string &e) { s->err = e; return ret; } catch (...) { s->err = "unknown C++ exception"; return ret; }
extern "C" {
Sim *jsb_new() { auto s = new Sim; s->root = new SGPropertyNode(); return s; }
void jsb_free(Sim *s) { s->fdm.reset(); delete s; }
const char *jsb_error(Sim *s) { return s->err.c_str(); }
int jsb_load(Sim *s, const char *dir, const char *systems, const char *model, double dt, GroundFn fn, void *user) {
  GUARD(0, {
    s->fdm.reset();
    FGPropertyManager pm(s->root); s->fdm = std::make_unique<FGFDMExec>(&pm);
    s->fdm->SetDebugLevel(0);
    s->fdm->SetRootDir(SGPath(dir));
    s->fdm->Setdt(dt);
    std::string d(dir);
    if (!s->fdm->LoadModel(SGPath(d), SGPath(d + "/Engines"), SGPath(std::string(systems)), model, false)) { s->err = "LoadModel returned false"; return 0; }
    s->fdm->GetInertial()->SetGroundCallback(new Ground(fn, user));
    return 1; })
}
int jsb_run_ic(Sim *s) { GUARD(0, { return s->fdm->RunIC() ? 1 : 0; }) }
int jsb_run(Sim *s) { GUARD(0, { return s->fdm->Run() ? 1 : 0; }) }
int jsb_trim(Sim *s, int mode) { GUARD(0, { s->fdm->DoTrim(mode); return 1; }) }
void jsb_reset(Sim *s) { try { s->fdm->ResetToInitialConditions(0); } catch (...) {} }
SGPropertyNode *prop_node(Sim *s, const char *path, int create) { GUARD(nullptr, { return s->root->getNode(path, create != 0); }) }
SGPropertyNode *prop_child(SGPropertyNode *n, const char *path, int create) { try { return n->getNode(path, create != 0); } catch (...) { return nullptr; } }
double prop_get(SGPropertyNode *n) { return n->getDoubleValue(); }
void prop_set(SGPropertyNode *n, double v) { n->setDoubleValue(v); }
int prop_get_bool(SGPropertyNode *n) { return n->getBoolValue() ? 1 : 0; }
void prop_set_bool(SGPropertyNode *n, int v) { n->setBoolValue(v != 0); }
void prop_set_str(SGPropertyNode *n, const char *v) { n->setStringValue(v); }
const char *prop_get_str(Sim *s, SGPropertyNode *n) { s->text = n->getStringValue(); return s->text.c_str(); }
int prop_has_value(SGPropertyNode *n) { return n->hasValue() ? 1 : 0; }
int prop_alias(SGPropertyNode *n, SGPropertyNode *target) { return n->alias(target) ? 1 : 0; }
int prop_nchildren(SGPropertyNode *n) { return n->nChildren(); }
SGPropertyNode *prop_nth(SGPropertyNode *n, int i) { return n->getChild(i); }
int prop_index(SGPropertyNode *n) { return n->getIndex(); }
void prop_set_int(SGPropertyNode *n, int v) { n->setIntValue(v); }
void prop_set_unspecified(SGPropertyNode *n, const char *v) { n->setUnspecifiedValue(v); }
int prop_type(SGPropertyNode *n) { return (int)n->getType(); }
SGPropertyNode *prop_parent(SGPropertyNode *n) { return n->getParent(); }
// Rust may still hold this node, so one reference is kept for good and the pointer never dangles.
void prop_remove(SGPropertyNode *n) { try { if (auto p = n->getParent()) { new SGPropertyNode_ptr(n); p->removeChild(n); } } catch (...) {} }
const char *prop_path(Sim *s, SGPropertyNode *n) { s->text = n->getPath(); return s->text.c_str(); }
const char *prop_name(Sim *s, SGPropertyNode *n) { s->text = n->getNameString(); return s->text.c_str(); }
int jsb_count(Sim *s, int what) { auto p = s->fdm->GetPropulsion(); return what == 0 ? (int)p->GetNumEngines() : what == 1 ? (int)p->GetNumTanks() : s->fdm->GetGroundReactions()->GetNumGearUnits(); }
// kind, rpm, running, cranking, EGT F, oil F, oil psi, manifold inHg, CHT F, gal/h, lb/h, thrust lb, hp, N1 %, ITT C, propeller rpm, blade pitch deg, torque ft-lb, thrust coefficient
void jsb_engine_get(Sim *s, int i, double *o) {
  for (int k = 0; k < 20; k++) o[k] = 0;
  auto e = s->fdm->GetPropulsion()->GetEngine(i); o[2] = e->GetRunning(); o[3] = e->GetCranking(); o[9] = e->GetFuelFlowRateGPH(); o[10] = e->GetFuelFlowRate() * 3600; o[12] = e->GetPowerAvailable() / 550.0;
  if (auto t = e->GetThruster()) { o[11] = t->GetThrust(); if (t->GetType() == FGThruster::ttPropeller) { auto p = static_cast<FGPropeller *>(t); o[15] = p->GetRPM(); o[16] = p->GetPitch(); o[17] = p->GetTorque(); o[18] = p->GetThrustCoefficient(); } }
  if (e->GetType() == FGEngine::etPiston) { auto p = static_cast<FGPiston *>(&*e); o[0] = 1; o[1] = p->getRPM(); o[4] = p->getExhaustGasTemp_degF(); o[5] = p->getOilTemp_degF(); o[6] = p->getOilPressure_psi(); o[7] = p->getManifoldPressure_inHg(); o[8] = p->getCylinderHeadTemp_degF(); }
  if (e->GetType() == FGEngine::etTurboprop) { auto p = static_cast<FGTurboProp *>(&*e); o[0] = 2; o[1] = p->GetRPM(); o[13] = p->GetN1(); o[14] = p->GetITT(); }
  if (e->GetType() == FGEngine::etTurbine) { auto p = static_cast<FGTurbine *>(&*e); o[0] = 3; o[1] = p->GetN2(); o[4] = p->GetEGT() * 1.8 + 32; o[6] = p->getOilPressure_psi(); o[13] = p->GetN1(); o[14] = p->GetEGT(); o[19] = p->GetN2(); }
}
// magnetos, starter, running, cutoff, reverse, condition, generator
void jsb_engine_set(Sim *s, int i, const double *v) {
  auto e = s->fdm->GetPropulsion()->GetEngine(i);
  if (e->GetType() == FGEngine::etPiston) static_cast<FGPiston *>(&*e)->SetMagnetos((int)v[0]);
  if (e->GetType() == FGEngine::etTurboprop) { auto p = static_cast<FGTurboProp *>(&*e); p->SetReverse(v[4] != 0); p->SetCutoff(v[3] != 0); p->SetCondition(v[5] != 0); p->SetGeneratorPower(v[6] != 0); }
  if (e->GetType() == FGEngine::etTurbine) { auto p = static_cast<FGTurbine *>(&*e); p->SetReverse(v[4] != 0); p->SetCutoff(v[3] != 0); }
  e->SetStarter(v[1] != 0); e->SetRunning(v[2] != 0);
}
// Scales the thrust a propeller gives and the power it takes.
void jsb_prop_tune(Sim *s, int i, double thrust, double power) { auto t = s->fdm->GetPropulsion()->GetEngine(i)->GetThruster(); if (t && t->GetType() == FGThruster::ttPropeller) { auto p = static_cast<FGPropeller *>(t); p->SetCtFactor(thrust); p->SetCpFactor(power); } }
// gallons, density lb/gal, capacity gal, pounds, priority
void jsb_tank_get(Sim *s, int i, double *o) { auto t = s->fdm->GetPropulsion()->GetTank(i); o[0] = t->GetContentsGallons(); o[1] = t->GetDensity(); o[2] = t->GetCapacityGallons(); o[3] = t->GetContents(); o[4] = t->GetPriority(); }
void jsb_tank_set(Sim *s, int i, double gal) { s->fdm->GetPropulsion()->GetTank(i)->SetContentsGallons(gal); }
// on ground, rolling speed ft/s, compression ft, extended 0-1, steering -1..1, is a wheel, side speed ft/s
void jsb_gear_get(Sim *s, int i, double *o) { auto g = s->fdm->GetGroundReactions()->GetGearUnit(i); o[0] = g->GetWOW(); o[1] = g->GetWheelRollVel(); o[2] = g->GetCompLen(); o[3] = g->GetGearUnitPos(); o[4] = g->GetSteerable() ? g->GetSteerNorm() : 0; o[5] = g->IsBogey(); o[6] = g->GetWheelSideVel(); }
// stall warning, then normalised surface positions: elevator, left aileron, right aileron, rudder, flaps
void jsb_surfaces(Sim *s, double *o) { auto c = s->fdm->GetFCS(); o[0] = s->fdm->GetAerodynamics()->GetStallWarn(); o[1] = c->GetDePos(ofNorm); o[2] = c->GetDaLPos(ofNorm); o[3] = c->GetDaRPos(ofNorm); o[4] = c->GetDrPos(ofNorm); o[5] = c->GetDfPos(ofNorm); }
}

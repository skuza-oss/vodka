// Experimental non-DXR variant. Let the original kernels execute their
// miss paths, including their normal output stores. Never follow a BVH.
struct HamMiss {
    float distance;
    void TraceRayInline(uint scene, uint flags, uint mask, RayDesc ray) {
        distance = ray.TMax;
    }
    bool Proceed() { return false; }
    uint CommittedStatus() { return COMMITTED_NOTHING; }
    float CommittedRayT() { return distance; }
    void Abort() {}
    void CommitNonOpaqueTriangleHit() {}

    // The hit and candidate branches are unreachable and folded by DXC.
    uint CandidateGeometryIndex() { return 0; }
    uint CandidateInstanceContributionToHitGroupIndex() { return 0; }
    uint CandidateInstanceID() { return 0; }
    uint CandidatePrimitiveIndex() { return 0; }
    float2 CandidateTriangleBarycentrics() { return 0; }
    bool CandidateTriangleFrontFace() { return false; }
    float CandidateTriangleRayT() { return 0; }
    uint CandidateType() { return 0; }
    uint CommittedGeometryIndex() { return 0; }
    uint CommittedInstanceContributionToHitGroupIndex() { return 0; }
    uint CommittedInstanceID() { return 0; }
    uint CommittedInstanceIndex() { return 0; }
    float3x4 CommittedObjectToWorld3x4() { return (float3x4)0; }
    uint CommittedPrimitiveIndex() { return 0; }
    float2 CommittedTriangleBarycentrics() { return 0; }
    bool CommittedTriangleFrontFace() { return false; }
};

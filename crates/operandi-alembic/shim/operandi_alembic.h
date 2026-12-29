/* Operandi's C interface to the Alembic library (Ogawa archives only).
 * GPL-3.0-or-later, Operandi. Every call catches C++ exceptions and turns
 * them into an error message; nothing throws across this boundary. */
#ifndef OPERANDI_ALEMBIC_H
#define OPERANDI_ALEMBIC_H
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

/* One polygon mesh in its own space, Operandi winding (counter-clockwise
 * seen from the front). uvs is NULL or holds two floats per corner;
 * normals is NULL or holds three floats per corner, in the mesh's space;
 * written as the N parameter, one per corner, when given. node is the
 * transform node holding the mesh (its OaNode index), or -1 at the top. */
typedef struct OaMesh {
    const char *name;
    const double *points; /* xyz per point */
    size_t point_count;
    const int32_t *face_counts;
    size_t face_count;
    const int32_t *indices;
    size_t index_count;
    const float *uvs;
    const float *normals;
    int64_t node;
} OaMesh;

/* One transform node (Alembic Xform): its name, its parent node's index
 * (-1 at the top), and its matrix, 16 doubles,
 * row-vector convention (translation in the last four). Nodes arrive in
 * order, each before its children and its meshes; indices count from 0.
 * inherits is zero if the matrix is independent of the parent's. */
typedef struct OaNode {
    const char *name;
    int64_t parent;
    double matrix[16];
    uint8_t inherits;
} OaNode;

/* Called once per transform node read; valid only during the call. */
typedef void (*OaNodeFn)(void *context, const OaNode *node);

/* Called once per mesh read; the data is valid only during the call. */
typedef void (*OaMeshFn)(void *context, const OaMesh *mesh);

/* Reads every transform node, polygon mesh and subdivision mesh at its
 * first sample, keeping the hierarchy. Returns 0, or 1 with a message. */
int oa_read(const char *path, void *context, OaNodeFn on_node, OaMeshFn on_mesh, char *error,
            size_t error_len);

/* Writes the transform nodes (each after its parent) and the meshes as
 * polygon meshes under their nodes, or under the archive top. Names must
 * be non-empty and unique among one parent's children. Returns 0, or 1
 * with a message. */
int oa_write(const char *path, const OaNode *nodes, size_t node_count, const OaMesh *meshes,
             size_t count, char *error, size_t error_len);

/* From now on a crash (a bad memory access, abort...) ends this process at
 * once with `code`, without the system's crash window or report. Only for
 * a helper process that does nothing but read one archive. */
void oa_exit_on_crash(int code);

#ifdef __cplusplus
}
#endif
#endif

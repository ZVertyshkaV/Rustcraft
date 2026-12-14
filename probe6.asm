OpCapability Shader
OpMemoryModel Logical GLSL450
OpEntryPoint GLCompute %main "main"
OpExecutionMode %main LocalSize 1 1 1
OpDecorate %s Block
OpMemberDecorate %s 0 Offset 0
OpDecorate %r ArrayStride 4
%void = OpTypeVoid
%fn = OpTypeFunction %void
%u32 = OpTypeInt 32 0
%arr = OpTypeRuntimeArray %u32
%s = OpTypeStruct %arr
%p = OpTypePointer Uniform %s
%v = OpVariable %p Uniform
%main = OpFunction %void None %fn
%l = OpLabel
OpReturn
OpFunctionEnd
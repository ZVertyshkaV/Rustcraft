OpCapability Shader
OpMemoryModel Logical GLSL450
OpEntryPoint GLCompute %main "main"
OpExecutionMode %main LocalSize 1 1 1
%void = OpTypeVoid
%fn = OpTypeFunction %void
%u32 = OpTypeInt 32 0
%s = OpTypeStruct %u32
%p = OpTypePointer Uniform %s
%v = OpVariable %p Uniform
OpDecorate %s Block
OpMemberDecorate %s 0 Offset 0
OpDecorate %v DescriptorSet 0
OpDecorate %v Binding 0
%main = OpFunction %void None %fn
%l = OpLabel
OpReturn
OpFunctionEnd